//! Hợp đồng giữa UI và lõi SFTP — "ổ cắm" để ghép backend thật.
//!
//! * UI → backend: [`BackendCommand`], gửi qua [`Backend::send`].
//! * backend → UI: [`BackendEvent`], đẩy vào [`EventSink`] (gọi được từ **mọi luồng**).
//!
//! Hiện có `backend::MockBackend`. Khi làm lõi SFTP thật chỉ cần viết một struct khác
//! implement [`Backend`] rồi đổi một dòng trong `backend::create`; model và UI không đổi.

use std::path::PathBuf;
use std::sync::Arc;

use super::account::Credentials;
use super::connections::{ConnectedDevice, DeviceId};

/// Ảnh chụp cấu hình tại thời điểm bật server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    pub port: u16,
    /// Tài khoản đã **lưu** (không phải bản nháp trong ô nhập).
    pub credentials: Credentials,
    pub shared_folder: PathBuf,
    pub log_path: PathBuf,
}

/// Lệnh từ UI gửi xuống lõi SFTP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendCommand {
    StartServer(ServerConfig),
    StopServer,
    /// Tài khoản mới; chỉ áp dụng cho các kết nối mở sau đó.
    UpdateCredentials(Credentials),
    /// Thư mục chia sẻ mới; chỉ áp dụng cho các kết nối mở sau đó.
    UpdateSharedFolder(PathBuf),
}

/// Sự kiện lõi SFTP báo ngược lên UI. Store gói thành `Action::Backend(..)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendEvent {
    ServerStarted,
    ServerStartFailed(String),
    /// `reason = None`: dừng theo yêu cầu; `Some(..)`: server tự dừng vì lỗi.
    ServerStopped { reason: Option<String> },
    DeviceConnected(ConnectedDevice),
    DeviceDisconnected(DeviceId),
}

/// Nơi backend đẩy sự kiện về UI. Gọi được từ mọi luồng; Store lo chuyển về luồng giao diện.
pub type EventSink = Arc<dyn Fn(BackendEvent) + Send + Sync + 'static>;

/// Cổng vào duy nhất của lõi SFTP.
///
/// BACKEND-HOOK(backend-trait): lõi SFTP thật implement trait này. `send` phải trả về ngay
/// (không chặn luồng UI); kết quả báo qua `EventSink` đã nhận lúc khởi tạo.
pub trait Backend: Send + Sync + 'static {
    fn send(&self, command: BackendCommand);
}
