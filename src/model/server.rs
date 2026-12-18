//! Khối 1 — Trạng thái server và địa chỉ kết nối.
//!
//! Gồm nút bật/tắt, địa chỉ `sftp://<ip>:<cổng>` kèm nút sao chép và ô chọn cổng.

use std::fmt;
use std::net::Ipv4Addr;

use super::bridge::{BackendCommand, ServerConfig};
use super::effect::{Effect, Effects};
use super::state::AppState;
use super::toast::ToastKind;
use super::Rev;

pub const DEFAULT_PORT: u16 = 2222;
/// Cổng nhỏ nhất cho phép — tránh dải cổng hệ thống (dưới 1024).
pub const MIN_PORT: u16 = 1024;
pub const MAX_PORT: u16 = u16::MAX;

/// Trạng thái server.
///
/// `Starting`/`Stopping` để UI hiện spinner và chặn bấm đúp; đồng thời khớp thực tế: bật/tắt
/// server thật là thao tác bất đồng bộ và có thể thất bại (ví dụ cổng đang bị chiếm).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerStatus {
    Stopped,
    Starting,
    Running,
    Stopping,
}

impl ServerStatus {
    pub fn is_running(self) -> bool {
        self == ServerStatus::Running
    }

    pub fn is_stopped(self) -> bool {
        self == ServerStatus::Stopped
    }

    /// Đang chuyển trạng thái → UI nên vô hiệu hoá nút bật/tắt.
    pub fn is_transitioning(self) -> bool {
        matches!(self, ServerStatus::Starting | ServerStatus::Stopping)
    }

    /// Nhãn hiển thị cạnh chấm trạng thái.
    pub fn label(self) -> &'static str {
        match self {
            ServerStatus::Stopped => "Đã dừng",
            ServerStatus::Starting => "Đang khởi động…",
            ServerStatus::Running => "Đang chạy",
            ServerStatus::Stopping => "Đang dừng…",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortError {
    Empty,
    NotANumber,
    OutOfRange,
}

impl fmt::Display for PortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PortError::Empty => f.write_str("Hãy nhập số cổng"),
            PortError::NotANumber => f.write_str("Cổng chỉ gồm chữ số"),
            PortError::OutOfRange => write!(f, "Cổng hợp lệ từ {MIN_PORT} đến {MAX_PORT}"),
        }
    }
}

/// Đọc số cổng từ văn bản người dùng gõ.
pub fn parse_port(input: &str) -> Result<u16, PortError> {
    let text = input.trim();
    if text.is_empty() {
        return Err(PortError::Empty);
    }
    if !text.chars().all(|c| c.is_ascii_digit()) {
        return Err(PortError::NotANumber);
    }
    // Toàn chữ số nên lỗi parse chỉ có thể là tràn số → coi như ngoài dải.
    match text.parse::<u32>().ok().and_then(|n| u16::try_from(n).ok()) {
        Some(port) if port >= MIN_PORT => Ok(port),
        _ => Err(PortError::OutOfRange),
    }
}

#[derive(Debug, Clone)]
pub struct ServerState {
    pub status: ServerStatus,
    /// BACKEND-HOOK(lan-address): địa chỉ IP LAN thật của máy — lấy lúc mở app bởi
    /// `backend::initial_state()` và cập nhật khi lõi phát hiện đổi mạng (`HostChanged`).
    pub host: Ipv4Addr,
    /// Cổng hợp lệ gần nhất; là cổng sẽ dùng khi bật server.
    pub port: u16,
    /// Nội dung ô nhập cổng; có thể đang gõ dở hoặc chưa hợp lệ.
    pub port_input: String,
    /// Tăng khi *code* (không phải người dùng gõ) ghi đè `port_input`; xem [`Rev`].
    pub port_rev: Rev,
}

impl ServerState {
    pub fn new(host: Ipv4Addr, port: u16) -> Self {
        Self {
            status: ServerStatus::Stopped,
            host,
            port,
            port_input: port.to_string(),
            port_rev: Rev::default(),
        }
    }

    /// Địa chỉ kết nối hiển thị và sao chép, ví dụ `sftp://192.168.2.195:2222`.
    pub fn url(&self) -> String {
        format!("sftp://{}:{}", self.host, self.port)
    }

    /// Lỗi của nội dung đang gõ trong ô cổng (nếu có) — để tô đỏ ô nhập và hiện chú thích.
    pub fn port_error(&self) -> Option<PortError> {
        parse_port(&self.port_input).err()
    }

    /// Chỉ đổi cổng được khi server đang dừng (đổi cổng cần khởi động lại server).
    pub fn can_edit_port(&self) -> bool {
        self.status.is_stopped()
    }
}

impl AppState {
    pub(super) fn on_toggle_server(&mut self, fx: &mut Effects) {
        match self.server.status {
            ServerStatus::Stopped => {
                if let Some(error) = self.server.port_error() {
                    self.notify(fx, ToastKind::Error, format!("Không thể bật server: {error}"));
                    return;
                }
                self.server.status = ServerStatus::Starting;
                // BACKEND-HOOK(start-server): yêu cầu lõi SFTP bắt đầu lắng nghe. Kết quả quay
                // lại qua BackendEvent::ServerStarted hoặc ServerStartFailed.
                let config = self.server_config();
                fx.push(Effect::Backend(BackendCommand::StartServer(config)));
            }
            ServerStatus::Running => {
                self.server.status = ServerStatus::Stopping;
                // BACKEND-HOOK(stop-server): yêu cầu lõi SFTP dừng và ngắt mọi kết nối. Kết quả
                // quay lại qua BackendEvent::ServerStopped.
                fx.push(Effect::Backend(BackendCommand::StopServer));
            }
            // Đang chuyển trạng thái: bỏ qua (UI cũng nên vô hiệu nút).
            ServerStatus::Starting | ServerStatus::Stopping => {}
        }
    }

    /// BACKEND-HOOK(auto-start): tự bật server ngay sau khi mở app. Đi qua đúng đường như khi người
    /// dùng bấm nút (Đang khởi động → Đang chạy, hoặc toast lỗi nếu không bật được: cổng bận, thư
    /// mục chia sẻ không còn…). Chỉ bật khi đang dừng, không bao giờ tắt một server đang chạy.
    pub(super) fn on_start_server(&mut self, fx: &mut Effects) {
        if self.server.status == ServerStatus::Stopped {
            self.on_toggle_server(fx);
        }
    }

    fn server_config(&self) -> ServerConfig {
        ServerConfig {
            port: self.server.port,
            credentials: self.account.saved.clone(),
            shared_folder: self.share.folder.clone(),
            log_path: self.connections.log_path.clone(),
        }
    }

    pub(super) fn on_copy_server_url(&mut self, fx: &mut Effects) {
        fx.push(Effect::CopyToClipboard(self.server.url()));
        if self.server.status.is_running() {
            self.notify(fx, ToastKind::Success, "Đã sao chép địa chỉ kết nối");
        } else {
            self.notify(
                fx,
                ToastKind::Warning,
                "Đã sao chép địa chỉ. Hãy bật server để thiết bị khác kết nối được",
            );
        }
    }

    pub(super) fn on_edit_port(&mut self, text: String, fx: &mut Effects) {
        if !self.server.can_edit_port() {
            return;
        }
        let previous = self.server.port;
        if let Ok(port) = parse_port(&text) {
            self.server.port = port;
        }
        self.server.port_input = text;
        self.persist_port_if_changed(previous, fx);
    }

    /// BACKEND-HOOK(update-port): cổng hợp lệ vừa đổi → báo lõi lưu lại để khôi phục ở lần mở
    /// app sau. Chỉ gửi khi giá trị thực sự đổi (gõ dở, gõ sai hoặc gõ lại đúng số cũ thì không).
    fn persist_port_if_changed(&self, previous: u16, fx: &mut Effects) {
        if self.server.port != previous {
            fx.push(Effect::Backend(BackendCommand::UpdatePort(self.server.port)));
        }
    }

    /// Chuẩn hoá nội dung ô cổng ("02222" → "2222"); nếu đang không hợp lệ thì hoàn tác về
    /// cổng hợp lệ gần nhất và báo lý do (giao diện không còn chỗ cho dòng lỗi cố định).
    pub(super) fn on_commit_port(&mut self, fx: &mut Effects) {
        if !self.server.can_edit_port() {
            return;
        }
        if let Some(error) = self.server.port_error() {
            let message = format!("{error}. Đã quay về cổng {}", self.server.port);
            self.notify(fx, ToastKind::Warning, message);
        }
        let canonical = self.server.port.to_string();
        if self.server.port_input != canonical {
            self.server.port_input = canonical;
            self.server.port_rev.bump();
        }
    }

    pub(super) fn on_step_port(&mut self, delta: i32, fx: &mut Effects) {
        if !self.server.can_edit_port() {
            return;
        }
        let previous = self.server.port;
        let stepped = i64::from(self.server.port) + i64::from(delta);
        let clamped = stepped.clamp(i64::from(MIN_PORT), i64::from(MAX_PORT));
        // `clamped` nằm trong [MIN_PORT, MAX_PORT] nên luôn vừa u16.
        let port = u16::try_from(clamped).unwrap_or(MAX_PORT);
        self.server.port = port;
        self.server.port_input = port.to_string();
        self.server.port_rev.bump();
        self.persist_port_if_changed(previous, fx);
    }

    pub(super) fn on_server_started(&mut self) {
        // BACKEND-HOOK(server-started): lõi SFTP báo đã lắng nghe thành công.
        if self.server.status == ServerStatus::Starting {
            self.server.status = ServerStatus::Running;
        }
    }

    pub(super) fn on_server_start_failed(&mut self, reason: String, fx: &mut Effects) {
        // BACKEND-HOOK(server-start-failed): lõi SFTP báo không khởi động được (cổng bị chiếm,
        // thiếu quyền, thư mục không tồn tại…).
        self.server.status = ServerStatus::Stopped;
        self.mark_all_devices_offline();
        self.notify(
            fx,
            ToastKind::Error,
            format!("Không thể khởi động server: {reason}"),
        );
    }

    pub(super) fn on_host_changed(&mut self, host: Ipv4Addr) {
        // BACKEND-HOOK(host-changed): lõi SFTP phát hiện IP LAN của máy đã đổi (đổi Wi-Fi,
        // bật/tắt VPN…). Cập nhật địa chỉ hiển thị và sao chép.
        self.server.host = host;
    }

    pub(super) fn on_server_stopped(&mut self, reason: Option<String>, fx: &mut Effects) {
        // BACKEND-HOOK(server-stopped): lõi SFTP báo đã dừng (theo yêu cầu hoặc do lỗi).
        self.server.status = ServerStatus::Stopped;
        // Giữ lại danh sách thiết bị: mọi thiết bị chuyển sang "đã ngắt kết nối".
        self.mark_all_devices_offline();
        if let Some(reason) = reason {
            self.notify(
                fx,
                ToastKind::Error,
                format!("Server đã dừng đột ngột: {reason}"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_ports() {
        assert_eq!(parse_port("2222"), Ok(2222));
        assert_eq!(parse_port("  8022 "), Ok(8022));
        assert_eq!(parse_port("02222"), Ok(2222));
        assert_eq!(parse_port("1024"), Ok(1024));
        assert_eq!(parse_port("65535"), Ok(65535));
    }

    #[test]
    fn rejects_invalid_ports() {
        assert_eq!(parse_port(""), Err(PortError::Empty));
        assert_eq!(parse_port("   "), Err(PortError::Empty));
        assert_eq!(parse_port("22a2"), Err(PortError::NotANumber));
        assert_eq!(parse_port("-1"), Err(PortError::NotANumber));
        assert_eq!(parse_port("+2222"), Err(PortError::NotANumber));
        assert_eq!(parse_port("1023"), Err(PortError::OutOfRange));
        assert_eq!(parse_port("65536"), Err(PortError::OutOfRange));
        assert_eq!(parse_port("99999999999999999999"), Err(PortError::OutOfRange));
    }

    #[test]
    fn url_uses_host_and_port() {
        let server = ServerState::new(Ipv4Addr::new(10, 0, 0, 7), 2222);
        assert_eq!(server.url(), "sftp://10.0.0.7:2222");
    }
}
