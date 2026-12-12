//! Khối 4 — Danh sách thiết bị đang kết nối và file log kết nối.

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::effect::{Effect, Effects};
use super::server::ServerStatus;
use super::state::AppState;
use super::toast::ToastKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Phone,
    Tablet,
    Laptop,
    Desktop,
    Unknown,
}

impl DeviceKind {
    pub fn label(self) -> &'static str {
        match self {
            DeviceKind::Phone => "Điện thoại",
            DeviceKind::Tablet => "Máy tính bảng",
            DeviceKind::Laptop => "Laptop",
            DeviceKind::Desktop => "Máy tính để bàn",
            DeviceKind::Unknown => "Thiết bị",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedDevice {
    pub id: DeviceId,
    pub name: String,
    pub ip: Ipv4Addr,
    pub kind: DeviceKind,
    pub connected_at: Instant,
}

impl ConnectedDevice {
    /// Đã kết nối được bao lâu (tính tại thời điểm gọi).
    pub fn connected_for(&self) -> Duration {
        self.connected_at.elapsed()
    }
}

#[derive(Debug, Clone)]
pub struct ConnectionsState {
    /// Thiết bị mới kết nối nhất nằm đầu danh sách.
    pub devices: Vec<ConnectedDevice>,
    /// BACKEND-HOOK(log-file): đường dẫn file log do lõi SFTP ghi. Hiện chỉ để hiển thị;
    /// khi ghép lõi thật, backend nhận đường dẫn này qua `ServerConfig::log_path`.
    pub log_path: PathBuf,
}

impl ConnectionsState {
    pub fn new(log_path: PathBuf) -> Self {
        Self {
            devices: Vec::new(),
            log_path,
        }
    }

    pub fn count(&self) -> usize {
        self.devices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.devices.is_empty()
    }

    /// Chuỗi hiển thị cạnh tiêu đề danh sách, ví dụ "0 thiết bị".
    pub fn count_label(&self) -> String {
        format!("{} thiết bị", self.devices.len())
    }
}

impl AppState {
    pub(super) fn on_device_connected(&mut self, device: ConnectedDevice) {
        // BACKEND-HOOK(device-connected): lõi SFTP báo có thiết bị mới vào.
        // Sự kiện đến muộn sau khi server đã tắt thì bỏ qua.
        if self.server.status != ServerStatus::Running {
            return;
        }
        if self
            .connections
            .devices
            .iter()
            .any(|existing| existing.id == device.id)
        {
            return;
        }
        self.connections.devices.insert(0, device);
    }

    pub(super) fn on_device_disconnected(&mut self, id: DeviceId) {
        // BACKEND-HOOK(device-disconnected): lõi SFTP báo một thiết bị đã rời đi.
        self.connections.devices.retain(|device| device.id != id);
    }

    pub(super) fn on_copy_log_path(&mut self, fx: &mut Effects) {
        let path = self.connections.log_path.display().to_string();
        fx.push(Effect::CopyToClipboard(path));
        self.notify(fx, ToastKind::Success, "Đã sao chép đường dẫn file log");
    }
}
