//! Backend giả lập: mô phỏng bật/tắt server và thiết bị kết nối/ngắt kết nối theo thời gian,
//! để giao diện có dữ liệu "sống" mà chưa cần lõi SFTP.
//!
//! Hành vi dùng để thử giao diện:
//! * Bật server mất khoảng 0,7 giây (giao diện hiện "Đang khởi động…").
//! * Các cổng 8080, 3389, 5357 luôn báo "đang được ứng dụng khác sử dụng" → thử luồng báo lỗi.
//! * Khi đang chạy, cứ vài giây lại có một thiết bị kết nối hoặc ngắt kết nối ngẫu nhiên.
//! * Tắt server mất khoảng 0,4 giây rồi toàn bộ thiết bị biến mất.
//!
//! Cách hoạt động cũng là mô hình cho backend thật: `send` trả về ngay, việc nặng chạy trên
//! luồng riêng, kết quả đẩy về giao diện qua [`EventSink`].

use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::model::{
    Backend, BackendCommand, BackendEvent, ConnectedDevice, DeviceId, DeviceKind, EventSink,
    ServerConfig,
};

const START_LATENCY: Duration = Duration::from_millis(700);
const STOP_LATENCY: Duration = Duration::from_millis(400);
/// Chu kỳ kiểm tra "có bị huỷ không" trong lúc chờ.
const CANCEL_POLL: Duration = Duration::from_millis(50);
const MAX_DEVICES: usize = 4;

/// Các cổng giả lập là "đang bị ứng dụng khác chiếm".
const BUSY_PORTS: [u16; 3] = [8080, 3389, 5357];

/// Kho thiết bị để mô phỏng: (tên, IP, loại).
const DEVICE_POOL: [(&str, [u8; 4], DeviceKind); 6] = [
    ("Pixel 8 Pro", [192, 168, 2, 34], DeviceKind::Phone),
    ("iPhone của Lan", [192, 168, 2, 41], DeviceKind::Phone),
    ("MacBook-Air-Minh", [192, 168, 2, 57], DeviceKind::Laptop),
    ("iPad Pro", [192, 168, 2, 62], DeviceKind::Tablet),
    ("DESKTOP-PC01", [192, 168, 2, 18], DeviceKind::Desktop),
    ("Galaxy-Tab-S9", [192, 168, 2, 73], DeviceKind::Tablet),
];

pub struct MockBackend {
    sink: EventSink,
    /// Tăng mỗi lần Start/Stop; luồng mô phỏng cũ thấy số này đổi thì tự dừng.
    epoch: Arc<AtomicU64>,
    next_device_id: Arc<AtomicU64>,
}

impl MockBackend {
    pub fn new(sink: EventSink) -> Self {
        Self {
            sink,
            epoch: Arc::new(AtomicU64::new(0)),
            next_device_id: Arc::new(AtomicU64::new(1)),
        }
    }

    fn next_epoch(&self) -> u64 {
        self.epoch.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn start(&self, config: ServerConfig) {
        let epoch = self.next_epoch();
        let sink = Arc::clone(&self.sink);
        let current = Arc::clone(&self.epoch);
        let ids = Arc::clone(&self.next_device_id);

        let spawned = thread::Builder::new()
            .name("peashare-mock-server".into())
            .spawn(move || {
                if !wait_unless_cancelled(&current, epoch, START_LATENCY) {
                    return;
                }
                if BUSY_PORTS.contains(&config.port) {
                    emit(
                        &sink,
                        BackendEvent::ServerStartFailed(format!(
                            "Cổng {} đang được ứng dụng khác sử dụng. Hãy chọn cổng khác",
                            config.port
                        )),
                    );
                    return;
                }
                emit(&sink, BackendEvent::ServerStarted);
                simulate_clients(&sink, &current, epoch, &ids);
            });

        if let Err(error) = spawned {
            emit(
                &self.sink,
                BackendEvent::ServerStartFailed(format!("Không tạo được luồng giả lập: {error}")),
            );
        }
    }

    fn stop(&self) {
        // Tăng epoch để huỷ luồng mô phỏng đang chạy (nếu có).
        let epoch = self.next_epoch();
        let sink = Arc::clone(&self.sink);
        let current = Arc::clone(&self.epoch);

        let spawned = thread::Builder::new()
            .name("peashare-mock-stop".into())
            .spawn(move || {
                if wait_unless_cancelled(&current, epoch, STOP_LATENCY) {
                    emit(&sink, BackendEvent::ServerStopped { reason: None });
                }
            });

        if spawned.is_err() {
            emit(&self.sink, BackendEvent::ServerStopped { reason: None });
        }
    }
}

impl Backend for MockBackend {
    fn send(&self, command: BackendCommand) {
        match command {
            BackendCommand::StartServer(config) => self.start(config),
            BackendCommand::StopServer => self.stop(),
            // Bản giả lập không có gì để áp dụng; backend thật cập nhật tại đây.
            BackendCommand::UpdateCredentials(_)
            | BackendCommand::UpdateSharedFolder(_)
            | BackendCommand::UpdatePort(_) => {}
        }
    }
}

fn emit(sink: &EventSink, event: BackendEvent) {
    (**sink)(event);
}

/// Ngủ `total`, nhưng thức dậy sớm nếu epoch đã đổi. Trả về `true` nếu ngủ đủ (chưa bị huỷ).
fn wait_unless_cancelled(current: &AtomicU64, epoch: u64, total: Duration) -> bool {
    let deadline = Instant::now() + total;
    loop {
        if current.load(Ordering::SeqCst) != epoch {
            return false;
        }
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        thread::sleep(CANCEL_POLL.min(deadline - now));
    }
}

/// Cứ vài giây lại cho một thiết bị vào hoặc ra, cho đến khi bị huỷ.
fn simulate_clients(sink: &EventSink, current: &AtomicU64, epoch: u64, ids: &AtomicU64) {
    let mut rng = Rng::from_clock();
    // (id thiết bị, chỉ số trong DEVICE_POOL)
    let mut active: Vec<(DeviceId, usize)> = Vec::new();

    loop {
        let pause = Duration::from_millis(2500 + rng.below(4500) as u64);
        if !wait_unless_cancelled(current, epoch, pause) {
            return;
        }

        let free: Vec<usize> = (0..DEVICE_POOL.len())
            .filter(|index| !active.iter().any(|(_, used)| used == index))
            .collect();
        let want_connect = active.is_empty() || (active.len() < MAX_DEVICES && rng.below(3) != 0);

        if want_connect && !free.is_empty() {
            let pool_index = free[rng.below(free.len())];
            let (name, octets, kind) = DEVICE_POOL[pool_index];
            let id = DeviceId(ids.fetch_add(1, Ordering::Relaxed));
            emit(
                sink,
                BackendEvent::DeviceConnected(ConnectedDevice {
                    id,
                    name: name.to_string(),
                    ip: Ipv4Addr::from(octets),
                    kind,
                    connected_at: Instant::now(),
                }),
            );
            active.push((id, pool_index));
        } else if !active.is_empty() {
            let (id, _) = active.remove(rng.below(active.len()));
            emit(sink, BackendEvent::DeviceDisconnected(id));
        }
    }
}

/// Bộ sinh số giả ngẫu nhiên (xorshift64) chỉ để tạo dữ liệu mô phỏng — KHÔNG dùng cho bảo mật.
struct Rng(u64);

impl Rng {
    fn from_clock() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        // xorshift không chấp nhận trạng thái 0.
        Self(nanos | 1)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Số ngẫu nhiên trong `0..n` (yêu cầu `n > 0`).
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::mpsc;

    use super::*;
    use crate::model::Credentials;

    const TIMEOUT: Duration = Duration::from_secs(5);

    fn config(port: u16) -> ServerConfig {
        ServerConfig {
            port,
            credentials: Credentials {
                username: "user".into(),
                password: "88888888".into(),
            },
            shared_folder: PathBuf::from("."),
            log_path: PathBuf::from("connection_log.txt"),
        }
    }

    fn backend_with_receiver() -> (MockBackend, mpsc::Receiver<BackendEvent>) {
        let (tx, rx) = mpsc::channel::<BackendEvent>();
        let sink: EventSink = Arc::new(move |event: BackendEvent| {
            let _ = tx.send(event);
        });
        (MockBackend::new(sink), rx)
    }

    #[test]
    fn free_port_starts_and_stop_cancels_simulation() {
        let (backend, rx) = backend_with_receiver();

        backend.send(BackendCommand::StartServer(config(2222)));
        assert_eq!(rx.recv_timeout(TIMEOUT).unwrap(), BackendEvent::ServerStarted);

        backend.send(BackendCommand::StopServer);
        let reason = loop {
            match rx.recv_timeout(TIMEOUT).unwrap() {
                BackendEvent::ServerStopped { reason } => break reason,
                _ => continue,
            }
        };
        assert_eq!(reason, None);
    }

    #[test]
    fn busy_port_fails_to_start() {
        let (backend, rx) = backend_with_receiver();

        backend.send(BackendCommand::StartServer(config(8080)));
        match rx.recv_timeout(TIMEOUT).unwrap() {
            BackendEvent::ServerStartFailed(reason) => assert!(reason.contains("8080")),
            other => panic!("sự kiện không mong đợi: {other:?}"),
        }
    }

    #[test]
    fn rng_below_stays_in_range() {
        let mut rng = Rng(12345);
        for n in 1..50 {
            assert!(rng.below(n) < n);
        }
    }
}
