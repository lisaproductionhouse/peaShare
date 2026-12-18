//! Lõi SFTP thật: [`SftpBackend`] implement `model::Backend` và thay thế `MockBackend`.
//!
//! ```text
//! UI ──Backend::send──▶ SftpBackend ──▶ runner (luồng + runtime riêng cho mỗi lần bật)
//!                            │               ├─ session/handler: SSH + SFTP, đường dẫn an toàn
//!                            │               └─ tracker: gom phiên theo IP → BackendEvent
//!                            └─▶ persist (ghi data/ trên luồng riêng)
//! UI ◀──EventSink── ServerStarted/…/DeviceConnected/DeviceActivity/HostChanged/Notice
//! ```
//!
//! Trạng thái dùng chung (thư mục chia sẻ, tài khoản, danh sách phiên, lịch sử thiết bị) sống ở
//! `SftpBackend` nên bền qua nhiều lần bật/tắt; đổi thư mục/tài khoản có hiệu lực NGAY mà không cần
//! khởi động lại server hay ngắt thiết bị đang kết nối.

mod clients;
mod handler;
mod runner;
mod session;
mod tracker;

use std::net::Ipv4Addr;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use crate::model::{Backend, BackendCommand, BackendEvent, EventSink, ServerConfig};

use super::bootstrap::bootstrap;
use super::netinfo;
use super::persist::Persister;
use runner::{set_shared, RunnerContext, ServerHandle};
use tracker::DeviceTracker;

/// Chu kỳ kiểm tra IP LAN có đổi không (đổi Wi-Fi, bật/tắt VPN…).
const HOST_POLL_INTERVAL: Duration = Duration::from_secs(15);

pub struct SftpBackend {
    ctx: RunnerContext,
    server: Mutex<Option<ServerHandle>>,
    persister: Persister,
}

impl SftpBackend {
    /// BACKEND-HOOK(factory): được `backend::create` gọi. Dựng trạng thái từ `bootstrap()` (cùng
    /// nguồn với `backend::initial_state()`), phát các thông báo khởi động (ví dụ không ghi được
    /// `data/`), rồi chờ lệnh từ giao diện. Backend không tự bật server; giao diện gửi lệnh bật ngay
    /// sau khi mở app (`Store::new` → `Action::StartServer`).
    pub fn new(sink: EventSink) -> Self {
        let boot = bootstrap();
        for (kind, message) in &boot.notices {
            sink(BackendEvent::Notice {
                kind: *kind,
                message: message.clone(),
            });
        }

        let ctx = RunnerContext {
            sink: sink.clone(),
            root: Arc::new(RwLock::new(boot.shared_folder.clone())),
            credentials: Arc::new(RwLock::new(boot.credentials.clone())),
            clients: Arc::new(Mutex::new(Vec::new())),
            tracker: Arc::new(Mutex::new(DeviceTracker::new())),
            next_client_id: Arc::new(AtomicU64::new(1)),
        };
        let persister = Persister::new(
            boot.data_dir_ok.then(|| boot.data_dir.clone()),
            sink.clone(),
        );
        spawn_host_watcher(sink, boot.host);

        Self {
            ctx,
            server: Mutex::new(None),
            persister,
        }
    }

    fn start(&self, config: ServerConfig) {
        let mut slot = lock(&self.server);
        if slot.as_ref().is_some_and(ServerHandle::is_running) {
            // Giao diện không bao giờ gửi hai lệnh bật liên tiếp; nếu có thì báo lỗi để giao diện
            // không kẹt ở "Đang khởi động".
            (self.ctx.sink)(BackendEvent::ServerStartFailed(
                "Lần chạy trước chưa dừng xong. Hãy thử lại sau giây lát.".to_string(),
            ));
            return;
        }
        match runner::spawn(self.ctx.clone(), config) {
            Ok(handle) => *slot = Some(handle),
            Err(message) => (self.ctx.sink)(BackendEvent::ServerStartFailed(message)),
        }
    }

    fn stop(&self) {
        let mut slot = lock(&self.server);
        match slot.as_mut() {
            Some(handle) if handle.is_running() => handle.request_stop(),
            // Không có gì đang chạy: báo đã dừng để giao diện không kẹt ở "Đang dừng".
            _ => (self.ctx.sink)(BackendEvent::ServerStopped { reason: None }),
        }
    }
}

impl Backend for SftpBackend {
    fn send(&self, command: BackendCommand) {
        match command {
            BackendCommand::StartServer(config) => self.start(config),
            BackendCommand::StopServer => self.stop(),
            BackendCommand::UpdateCredentials(credentials) => {
                // Hiệu lực ngay với mọi lượt đăng nhập kế tiếp; phiên đang mở không bị ngắt.
                set_shared(&self.ctx.credentials, credentials.clone());
                self.persister.credentials(credentials);
            }
            BackendCommand::UpdateSharedFolder(folder) => {
                // Hiệu lực ngay, kể cả với phiên đang mở: `SftpHandler` đọc lại thư mục gốc ở mỗi lệnh.
                set_shared(&self.ctx.root, folder.clone());
                self.persister.shared_folder(folder);
            }
            BackendCommand::UpdatePort(port) => self.persister.port(port),
        }
    }
}

/// Theo dõi IP LAN của máy; báo `HostChanged` khi đổi để địa chỉ hiển thị luôn đúng.
fn spawn_host_watcher(sink: EventSink, initial: Ipv4Addr) {
    let spawned = std::thread::Builder::new()
        .name("peashare-netwatch".to_string())
        .spawn(move || {
            let mut last = initial;
            loop {
                std::thread::sleep(HOST_POLL_INTERVAL);
                if let Some(ip) = netinfo::detect_lan_ipv4() {
                    if ip != last {
                        log::info!(target: "app", "IP LAN đổi: {last} → {ip}");
                        last = ip;
                        sink(BackendEvent::HostChanged(ip));
                    }
                }
            }
        });
    if let Err(error) = spawned {
        log::warn!(target: "app", "Không tạo được luồng theo dõi mạng: {error}");
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
