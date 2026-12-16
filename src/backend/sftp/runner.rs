//! Vòng đời máy chủ SSH/SFTP: mở cổng → nạp host key → chấp nhận kết nối → dừng khi được yêu cầu.
//!
//! Bản EGUI chạy máy chủ MÃI MÃI. Giao diện GPUI có nút Bật/Tắt nên ở đây mỗi lần bật là một luồng
//! riêng chạy một Tokio runtime riêng. Tắt server = kết thúc vòng chấp nhận kết nối rồi huỷ cả
//! runtime: mọi phiên đang mở bị cắt, socket được đóng, cổng được trả lại ngay — không cần từng
//! phiên tự biết cách dừng. Cấu hình SSH và logic từng phiên giữ nguyên như bản EGUI.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use russh::{MethodKind, MethodSet};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

use crate::model::{BackendEvent, EventSink, ServerConfig};

use super::clients::{self, ClientInfo, ConnectedClients, SharedCredentials, SharedRoot};
use super::session::SshServer;
use super::tracker::DeviceTracker;
use crate::backend::storage;

/// Chu kỳ đẩy số liệu thiết bị/truyền tải lên giao diện. Đủ mượt để thấy số liệu chạy mà không bắt
/// giao diện vẽ lại quá dày.
const PUBLISH_INTERVAL: Duration = Duration::from_millis(500);
/// Dọn danh sách phiên đã ngắt cũ mỗi bấy nhiêu nhịp đẩy số liệu (~1 phút).
const PRUNE_EVERY_TICKS: u32 = 120;
/// Thời gian chờ tối đa để runtime dọn dẹp khi tắt server.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(3);

/// Mọi thứ máy chủ cần, dùng chung giữa các lần bật/tắt (trạng thái bền của backend).
#[derive(Clone)]
pub(super) struct RunnerContext {
    pub(super) sink: EventSink,
    pub(super) root: SharedRoot,
    pub(super) credentials: SharedCredentials,
    pub(super) clients: ConnectedClients,
    pub(super) tracker: Arc<Mutex<DeviceTracker>>,
    pub(super) next_client_id: Arc<AtomicU64>,
}

/// Điều khiển một lần chạy của máy chủ.
pub(super) struct ServerHandle {
    stop: Option<oneshot::Sender<()>>,
    done: Arc<AtomicBool>,
}

impl ServerHandle {
    /// `true` cho tới khi luồng máy chủ đã dọn dẹp xong (ngay trước khi báo trạng thái cuối).
    pub(super) fn is_running(&self) -> bool {
        !self.done.load(Ordering::Acquire)
    }

    pub(super) fn request_stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

/// Bật máy chủ trên một luồng mới. Kết quả báo về qua `ctx.sink`:
/// `ServerStarted` / `ServerStartFailed`, và về sau `ServerStopped`.
pub(super) fn spawn(ctx: RunnerContext, config: ServerConfig) -> Result<ServerHandle, String> {
    let (stop_tx, stop_rx) = oneshot::channel();
    let done = Arc::new(AtomicBool::new(false));
    let thread_done = done.clone();
    std::thread::Builder::new()
        .name("peashare-server".to_string())
        .spawn(move || run(ctx, config, stop_rx, thread_done))
        .map_err(|e| format!("Không thể tạo luồng chạy máy chủ: {e}"))?;
    Ok(ServerHandle {
        stop: Some(stop_tx),
        done,
    })
}

enum Outcome {
    /// Dừng theo yêu cầu.
    Stopped,
    /// Chưa kịp chạy đã lỗi (cổng bận, thiếu quyền, thư mục không tồn tại…).
    StartFailed(String),
    /// Đang chạy thì dừng vì lỗi.
    Crashed(String),
}

/// Bảo đảm giao diện không bao giờ kẹt ở "Đang chạy/Đang khởi động" nếu luồng máy chủ chết bất
/// ngờ (ví dụ panic): `Drop` chạy cả khi unwinding.
struct FinishGuard {
    sink: EventSink,
    done: Arc<AtomicBool>,
    finished: bool,
}

impl Drop for FinishGuard {
    fn drop(&mut self) {
        if !self.finished {
            self.done.store(true, Ordering::Release);
            (self.sink)(BackendEvent::ServerStopped {
                reason: Some("Lỗi nội bộ: máy chủ đã dừng bất ngờ.".to_string()),
            });
        }
    }
}

fn run(
    ctx: RunnerContext,
    config: ServerConfig,
    stop_rx: oneshot::Receiver<()>,
    done: Arc<AtomicBool>,
) {
    let mut guard = FinishGuard {
        sink: ctx.sink.clone(),
        done: done.clone(),
        finished: false,
    };

    let outcome = match build_runtime() {
        Err(e) => Outcome::StartFailed(format!("Không thể khởi tạo bộ chạy nền của máy chủ: {e}")),
        Ok(runtime) => {
            let outcome = runtime.block_on(serve(&ctx, &config, stop_rx));
            // Huỷ mọi tác vụ còn lại: các phiên đang mở bị cắt (`Drop for SshSession` ghi nhận
            // ngắt kết nối), socket đóng, cổng được trả lại.
            runtime.shutdown_timeout(SHUTDOWN_GRACE);
            outcome
        }
    };

    // Phát nốt số liệu cuối (tổng kết đợt vừa bị cắt, thiết bị chuyển sang "đã ngắt") TRƯỚC khi
    // báo trạng thái, để giao diện nhận đủ theo đúng thứ tự.
    flush_devices(&ctx);

    guard.finished = true;
    // Đặt cờ trước khi báo: nếu giao diện bật lại ngay sau `ServerStopped` thì lần bật sau không
    // còn thấy lần chạy này là "đang chạy".
    done.store(true, Ordering::Release);
    match outcome {
        Outcome::Stopped => {
            log::info!(target: "app", "Server đã dừng theo yêu cầu");
            (ctx.sink)(BackendEvent::ServerStopped { reason: None });
        }
        Outcome::StartFailed(message) => {
            log::error!(target: "app", "Không khởi động được server: {message}");
            (ctx.sink)(BackendEvent::ServerStartFailed(message));
        }
        Outcome::Crashed(message) => {
            log::error!(target: "app", "Server dừng do lỗi: {message}");
            (ctx.sink)(BackendEvent::ServerStopped {
                reason: Some(message),
            });
        }
    }
}

fn build_runtime() -> std::io::Result<tokio::runtime::Runtime> {
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(2, 4);
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(workers)
        .thread_name("peashare-sftp")
        .enable_all()
        .build()
}

async fn serve(
    ctx: &RunnerContext,
    config: &ServerConfig,
    mut stop_rx: oneshot::Receiver<()>,
) -> Outcome {
    // Áp dụng đúng bản chụp cấu hình lúc bật (các lệnh cập nhật trước đó đã làm việc này rồi; làm
    // lại ở đây để lần bật luôn nhất quán với những gì giao diện đang hiển thị).
    set_shared(&ctx.credentials, config.credentials.clone());
    set_shared(&ctx.root, config.shared_folder.clone());
    // Mỗi lần bật là một lượt mới: danh sách phiên bắt đầu trống (lịch sử thiết bị do
    // `DeviceTracker` giữ, không nằm ở đây).
    lock(&ctx.clients).clear();

    if !config.shared_folder.is_dir() {
        return Outcome::StartFailed(format!(
            "Thư mục chia sẻ không tồn tại hoặc không truy cập được: {}",
            config.shared_folder.display()
        ));
    }

    // Mở cổng TRƯỚC khi nạp host key: lỗi phổ biến nhất (cổng bận) báo ngay, không phải chờ sinh khoá.
    let listener = match TcpListener::bind(("0.0.0.0", config.port)).await {
        Ok(listener) => listener,
        Err(e) => return Outcome::StartFailed(describe_bind_error(config.port, &e)),
    };

    let data_dir = match storage::ensure_data_dir() {
        Ok(dir) => dir,
        Err(message) => return Outcome::StartFailed(message),
    };
    // Sinh khoá host (chỉ xảy ra 1 LẦN DUY NHẤT, lần đầu mở app) tốn CPU, có thể mất vài giây.
    // Chạy qua `spawn_blocking` để không chiếm dụng luồng async — các lần sau chỉ ĐỌC lại key đã
    // lưu nên gần như tức thời.
    let host_keys =
        match tokio::task::spawn_blocking(move || storage::load_or_create_host_keys(&data_dir))
            .await
        {
            Ok(Ok(keys)) => keys,
            Ok(Err(message)) => return Outcome::StartFailed(message),
            Err(e) => return Outcome::StartFailed(format!("Lỗi nội bộ khi tạo host key: {e}")),
        };

    let ssh_config = Arc::new(build_ssh_config(host_keys));
    let factory = SshServer {
        root: ctx.root.clone(),
        credentials: ctx.credentials.clone(),
        clients: ctx.clients.clone(),
        next_client_id: ctx.next_client_id.clone(),
    };

    // Quét định kỳ để chốt các đợt truyền đã "im hơi" đủ lâu thành tổng kết (xem
    // `clients::sweep_stale_batches` để biết lý do cần một tác vụ nền riêng).
    tokio::spawn(sweeper(ctx.clients.clone()));
    // Đẩy số liệu thiết bị/truyền tải lên giao diện.
    tokio::spawn(publisher(ctx.clone()));

    log::info!(target: "app", "Server bắt đầu lắng nghe tại 0.0.0.0:{}", config.port);
    (ctx.sink)(BackendEvent::ServerStarted);

    tokio::select! {
        _ = &mut stop_rx => Outcome::Stopped,
        _ = accept_loop(listener, ssh_config, factory) => {
            Outcome::Crashed("Vòng chấp nhận kết nối đã kết thúc bất ngờ.".to_string())
        }
    }
}

/// Cấu hình SSH giữ nguyên như bản EGUI (đã chỉnh để tương thích client di động đời cũ).
fn build_ssh_config(host_keys: Vec<russh::keys::PrivateKey>) -> russh::server::Config {
    // CHỈ quảng bá "password" là phương thức đăng nhập hợp lệ. Mặc định russh quảng bá TẤT CẢ phương
    // thức (kể cả publickey/keyboard-interactive) — một số thư viện SFTP trên điện thoại tự thử
    // publickey trước, và (xem SshSession::auth_publickey_offered) nếu server phản hồi mập mờ ở
    // bước đó, client có thể coi là lỗi và bỏ cuộc thay vì thử tiếp mật khẩu. Giới hạn ngay từ đầu
    // tránh hoàn toàn tình huống đó.
    let mut methods = MethodSet::empty();
    methods.push(MethodKind::Password);

    // QUAN TRỌNG: loại "diffie-hellman-group-exchange-sha256/sha1" khỏi danh sách kex ưu tiên. Bản
    // thân russh có một giới hạn nội bộ: nếu client (thường là các app SFTP đời cũ trên điện thoại)
    // đề nghị group-size < 2048 bit cho kiểu trao đổi khoá này, russh sẽ HUỶ KẾT NỐI thẳng thay vì
    // tự nâng lên 2048 và tiếp tục — thấy rõ trong log thực tế: "Invalid config: min_group_size must
    // be at least 2048 bits". Bỏ hẳn kiểu group-exchange, đồng thời bổ sung "group14-sha1" (cũ nhưng
    // gần như mọi thư viện SSH đều hỗ trợ) làm phương án cuối, để các client đời cũ vẫn có một kiểu
    // kex CỐ ĐỊNH (không cần thương lượng kích thước) để bắt tay thành công.
    let preferred = russh::Preferred {
        kex: std::borrow::Cow::Owned(vec![
            russh::kex::CURVE25519,
            russh::kex::CURVE25519_PRE_RFC_8731,
            russh::kex::DH_G18_SHA512,
            russh::kex::DH_G17_SHA512,
            russh::kex::DH_G16_SHA512,
            russh::kex::DH_G15_SHA512,
            russh::kex::DH_G14_SHA256,
            russh::kex::DH_G14_SHA1,
            russh::kex::EXTENSION_SUPPORT_AS_CLIENT,
            russh::kex::EXTENSION_SUPPORT_AS_SERVER,
            russh::kex::EXTENSION_OPENSSH_STRICT_KEX_AS_CLIENT,
            russh::kex::EXTENSION_OPENSSH_STRICT_KEX_AS_SERVER,
        ]),
        ..Default::default()
    };

    russh::server::Config {
        keys: host_keys,
        methods,
        preferred,
        auth_rejection_time: Duration::from_secs(1),
        auth_rejection_time_initial: Some(Duration::from_secs(0)),
        // Hàng đợi gói tin của mỗi kênh (mặc định russh: 100). Vòng nhận của russh DỪNG chờ khi hàng
        // đợi đầy; nếu lúc đó luồng SFTP đang chờ client mở rộng cửa sổ gửi thì gói WINDOW_ADJUST
        // nằm phía sau không bao giờ được đọc → treo hẳn. Gặp khi client gửi dồn dập hàng trăm yêu
        // cầu đọc cùng lúc (ví dụ `get` của Python/paramiko với file lớn hơn vài MB). 1024 gói
        // (tối đa ~32 MB dữ liệu chờ ghi trên một kênh) đủ cho file tới ~34 MB kể cả với client
        // kiểu đó; các client thông thường (OpenSSH, WinSCP, FileZilla, app di động) chỉ gửi vài chục
        // yêu cầu cùng lúc nên không bao giờ chạm tới ngưỡng này.
        channel_buffer_size: 1024,
        // Gửi ngay các gói nhỏ (phản hồi SFTP ngắn) thay vì chờ gộp của thuật toán Nagle — giảm độ
        // trễ của giao thức hỏi-đáp như SFTP. Socket được bật `TCP_NODELAY` trong `accept_loop`.
        nodelay: true,
        ..Default::default()
    }
}

async fn accept_loop(
    listener: TcpListener,
    config: Arc<russh::server::Config>,
    factory: SshServer,
) {
    loop {
        let (stream, peer) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(e) => {
                // Lỗi tạm thời (hết file descriptor, kết nối bị huỷ giữa chừng…): ghi log, nghỉ chút
                // rồi thử tiếp, không để vòng lặp quay dồn dập.
                log::warn!(target: "app", "accept() lỗi: {e}");
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
        };
        if config.nodelay {
            if let Err(e) = stream.set_nodelay(true) {
                log::warn!(target: "app", "set_nodelay() lỗi: {e}");
            }
        }
        let handler = factory.new_session(Some(peer));
        let config = config.clone();
        tokio::spawn(async move {
            match russh::server::run_stream(config, stream, handler).await {
                Ok(session) => {
                    if let Err(e) = session.await {
                        log::warn!(target: "app", "Phien ket noi ket thuc do loi/dong: {e}");
                    }
                }
                Err(e) => log::warn!(target: "app", "Bat tay SSH that bai: {e}"),
            }
        });
    }
}

async fn sweeper(clients: ConnectedClients) {
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        clients::sweep_stale_batches(&clients);
    }
}

async fn publisher(ctx: RunnerContext) {
    let mut ticks: u32 = 0;
    loop {
        tokio::time::sleep(PUBLISH_INTERVAL).await;
        let sessions = snapshot(&ctx.clients);
        let events = lock(&ctx.tracker).tick(&sessions, Instant::now());
        for event in events {
            (ctx.sink)(event);
        }
        ticks = ticks.wrapping_add(1);
        if ticks % PRUNE_EVERY_TICKS == 0 {
            clients::prune_disconnected(&ctx.clients);
        }
    }
}

/// Lần phát cuối khi máy chủ dừng: số liệu còn sót, rồi đánh dấu mọi thiết bị đã ngắt.
fn flush_devices(ctx: &RunnerContext) {
    let sessions = snapshot(&ctx.clients);
    let events = {
        let mut tracker = lock(&ctx.tracker);
        let mut events = tracker.tick(&sessions, Instant::now());
        events.extend(tracker.close_all());
        events
    };
    for event in events {
        (ctx.sink)(event);
    }
}

fn describe_bind_error(port: u16, error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::AddrInUse => {
            format!("Cổng {port} đang được ứng dụng khác sử dụng. Hãy chọn cổng khác.")
        }
        std::io::ErrorKind::PermissionDenied => format!(
            "Không có quyền mở cổng {port} (có thể cổng đang bị hệ thống giữ chỗ hoặc bị phần mềm \
             bảo mật chặn). Hãy chọn cổng khác."
        ),
        _ => format!("Không thể mở cổng {port}: {error}"),
    }
}

fn snapshot(clients: &ConnectedClients) -> Vec<ClientInfo> {
    lock(clients).clone()
}

/// Khoá mutex, chấp nhận cả khi một luồng khác đã panic khi đang giữ khoá (dữ liệu ở đây chỉ là số
/// liệu hiển thị nên vẫn dùng được).
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(super) fn set_shared<T>(shared: &Arc<std::sync::RwLock<T>>, value: T) {
    *shared
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = value;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bind_errors_are_explained_in_vietnamese() {
        let busy = std::io::Error::from(std::io::ErrorKind::AddrInUse);
        assert_eq!(
            describe_bind_error(2222, &busy),
            "Cổng 2222 đang được ứng dụng khác sử dụng. Hãy chọn cổng khác."
        );
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(describe_bind_error(2222, &denied).contains("Không có quyền mở cổng 2222"));
        let other = std::io::Error::other("lỗi lạ");
        assert!(describe_bind_error(2222, &other).starts_with("Không thể mở cổng 2222:"));
    }
}
