//! Khối 4 — Danh sách thiết bị và file log kết nối.
//!
//! Mỗi thiết bị (gom theo địa chỉ IP) có đúng **một hàng** trong suốt phiên chạy của app:
//! khi ngắt kết nối, hàng vẫn được giữ lại và đánh dấu "đã ngắt kết nối"; nếu cùng IP đó kết
//! nối lại thì hàng cũ được cập nhật lại thành "đang kết nối" (không thêm hàng mới).

use std::collections::HashMap;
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

/// Hướng truyền dữ liệu, tính từ phía máy tính đang chạy app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferDirection {
    /// Thiết bị gửi dữ liệu LÊN máy tính (máy tính đang *nhận*).
    Upload,
    /// Thiết bị tải dữ liệu XUỐNG từ máy tính (máy tính đang *gửi*).
    Download,
}

/// File đang được truyền dở của một thiết bị (chỉ có khi đang có file mở).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentFile {
    /// Tên file (không kèm đường dẫn).
    pub name: String,
    /// Số byte đã truyền của file này.
    pub done: u64,
    /// Tổng dung lượng của file nếu biết. Tải xuống luôn biết; tải lên chỉ biết khi client báo
    /// trước kích thước lúc mở file (nhiều client không báo).
    pub total: Option<u64>,
    /// Số file KHÁC cũng đang truyền cùng lúc trên thiết bị này (0 nếu chỉ có một file).
    pub others: u32,
}

/// Số liệu của một đợt truyền, đã gộp theo thiết bị (theo địa chỉ IP).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferInfo {
    pub direction: TransferDirection,
    /// Số file đã truyền xong trong đợt.
    pub files: u32,
    /// Tổng số byte đã truyền của cả đợt.
    pub bytes: u64,
    /// Thời gian của cả đợt (đang truyền: tính đến hiện tại; đã xong: tổng thời gian).
    pub elapsed: Duration,
    /// Tốc độ trung bình của cả đợt (byte/giây); 0 nếu chưa đo được.
    pub avg_bps: u64,
    /// Tên file cuối cùng của đợt — dùng để hiện tên khi đợt chỉ có một file.
    pub last_filename: String,
    /// File đang truyền dở; `None` khi đợt đã xong, hoặc khi tạm không có file nào đang mở
    /// (giữa hai file, hoặc đang chờ chốt đợt).
    pub current: Option<CurrentFile>,
}

/// Hoạt động truyền tải gần nhất của một thiết bị.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceActivity {
    /// Chưa truyền gì.
    Idle,
    /// Đang có đợt truyền diễn ra.
    Active(TransferInfo),
    /// Đợt truyền gần nhất đã xong (giữ lại cho tới khi có đợt mới).
    Finished(TransferInfo),
}

/// Trạng thái "sống" của một thiết bị: còn kết nối không, và đang/vừa truyền gì.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceLive {
    pub online: bool,
    /// Thời điểm ngắt kết nối; `None` khi đang kết nối.
    pub offline_since: Option<Instant>,
    pub activity: DeviceActivity,
}

impl DeviceLive {
    pub fn online() -> Self {
        Self {
            online: true,
            offline_since: None,
            activity: DeviceActivity::Idle,
        }
    }

    /// Đã ngắt kết nối được bao lâu (`None` nếu đang kết nối).
    pub fn offline_for(&self) -> Option<Duration> {
        self.offline_since.map(|since| since.elapsed())
    }
}

#[derive(Debug, Clone)]
pub struct ConnectionsState {
    /// Mỗi thiết bị một hàng; thiết bị mới kết nối nhất nằm đầu danh sách. Hàng của thiết bị
    /// đã ngắt kết nối vẫn được giữ (xem [`ConnectionsState::live`]).
    pub devices: Vec<ConnectedDevice>,
    /// BACKEND-HOOK(log-file): đường dẫn file log do lõi SFTP ghi (`data/connection_log.txt`).
    pub log_path: PathBuf,
    /// Trạng thái "sống" theo từng thiết bị; luôn có một mục cho mỗi hàng trong `devices`.
    live: HashMap<DeviceId, DeviceLive>,
}

impl ConnectionsState {
    pub fn new(log_path: PathBuf) -> Self {
        Self {
            devices: Vec::new(),
            log_path,
            live: HashMap::new(),
        }
    }

    /// Số thiết bị ĐANG kết nối (không tính thiết bị đã ngắt).
    pub fn count(&self) -> usize {
        self.devices
            .iter()
            .filter(|device| self.is_online(device.id))
            .count()
    }

    /// `true` khi chưa có hàng nào (kể cả hàng "đã ngắt kết nối").
    pub fn is_empty(&self) -> bool {
        self.devices.is_empty()
    }

    /// Chuỗi hiển thị cạnh tiêu đề danh sách, ví dụ "2 thiết bị" (chỉ đếm thiết bị đang kết nối).
    pub fn count_label(&self) -> String {
        format!("{} thiết bị", self.count())
    }

    pub fn is_online(&self, id: DeviceId) -> bool {
        self.live.get(&id).map_or(true, |live| live.online)
    }

    /// Trạng thái "sống" của thiết bị (mặc định: đang kết nối, chưa truyền gì).
    pub fn live(&self, id: DeviceId) -> DeviceLive {
        self.live
            .get(&id)
            .cloned()
            .unwrap_or_else(DeviceLive::online)
    }
}

impl AppState {
    pub(super) fn on_device_connected(&mut self, device: ConnectedDevice) {
        // BACKEND-HOOK(device-connected): lõi SFTP báo có thiết bị vào (hoặc vào lại).
        // Sự kiện đến muộn sau khi server đã tắt thì bỏ qua.
        if self.server.status != ServerStatus::Running {
            return;
        }
        let connections = &mut self.connections;

        // Gộp hàng: cùng id (báo lại), hoặc cùng IP với một hàng đã ngắt kết nối (kết nối lại).
        let existing = connections.devices.iter().position(|row| {
            row.id == device.id
                || (row.ip == device.ip
                    && !connections
                        .live
                        .get(&row.id)
                        .map_or(true, |live| live.online))
        });
        let mut activity = DeviceActivity::Idle;
        if let Some(position) = existing {
            let old = connections.devices.remove(position);
            if let Some(live) = connections.live.remove(&old.id) {
                // Giữ dòng tổng kết của lần trước cho tới khi có đợt truyền mới.
                if let DeviceActivity::Finished(info) = live.activity {
                    activity = DeviceActivity::Finished(info);
                }
            }
        }
        connections.live.insert(
            device.id,
            DeviceLive {
                online: true,
                offline_since: None,
                activity,
            },
        );
        connections.devices.insert(0, device);
    }

    pub(super) fn on_device_disconnected(&mut self, id: DeviceId) {
        // BACKEND-HOOK(device-disconnected): thiết bị không còn kết nối nào. Giữ lại hàng để
        // người dùng còn xem được tổng kết lần truyền cuối.
        if let Some(live) = self.connections.live.get_mut(&id) {
            if live.online {
                live.online = false;
                live.offline_since = Some(Instant::now());
            }
            // Thiết bị đã ngắt thì không thể còn "đang truyền".
            if matches!(live.activity, DeviceActivity::Active(_)) {
                live.activity = DeviceActivity::Idle;
            }
        }
    }

    pub(super) fn on_device_activity(&mut self, id: DeviceId, activity: DeviceActivity) {
        // BACKEND-HOOK(device-activity): số liệu truyền tải đã gộp theo thiết bị. Chấp nhận cả
        // lúc server đang dừng dở (tổng kết cuối cùng đến ngay trước ServerStopped).
        if !matches!(
            self.server.status,
            ServerStatus::Running | ServerStatus::Stopping
        ) {
            return;
        }
        if let Some(live) = self.connections.live.get_mut(&id) {
            // Một sự kiện "đang truyền" đến muộn sau khi thiết bị đã ngắt thì bỏ qua.
            if !live.online && matches!(activity, DeviceActivity::Active(_)) {
                return;
            }
            live.activity = activity;
        }
    }

    /// Server đã dừng (theo yêu cầu hoặc do lỗi): mọi thiết bị đều không còn kết nối, nhưng hàng
    /// và dòng tổng kết vẫn được giữ lại.
    pub(super) fn mark_all_devices_offline(&mut self) {
        let now = Instant::now();
        let connections = &mut self.connections;
        for device in &connections.devices {
            let live = connections
                .live
                .entry(device.id)
                .or_insert_with(DeviceLive::online);
            if live.online {
                live.online = false;
                live.offline_since = Some(now);
            }
            if matches!(live.activity, DeviceActivity::Active(_)) {
                live.activity = DeviceActivity::Idle;
            }
        }
    }

    pub(super) fn on_copy_log_path(&mut self, fx: &mut Effects) {
        let path = self.connections.log_path.display().to_string();
        fx.push(Effect::CopyToClipboard(path));
        self.notify(fx, ToastKind::Success, "Đã sao chép đường dẫn file log");
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::model::action::Action;
    use crate::model::bridge::BackendEvent;

    fn running_state() -> AppState {
        let mut state = AppState::new(
            Ipv4Addr::new(192, 168, 2, 195),
            PathBuf::from("/share"),
            PathBuf::from("/app/data/connection_log.txt"),
        );
        state.reduce(Action::ToggleServer);
        state.reduce(Action::Backend(BackendEvent::ServerStarted));
        assert_eq!(state.server.status, ServerStatus::Running);
        state
    }

    fn phone(id: u64, last_octet: u8) -> ConnectedDevice {
        ConnectedDevice {
            id: DeviceId(id),
            name: format!("192.168.2.{last_octet}"),
            ip: Ipv4Addr::new(192, 168, 2, last_octet),
            kind: DeviceKind::Unknown,
            connected_at: Instant::now(),
        }
    }

    fn info(files: u32, bytes: u64) -> TransferInfo {
        TransferInfo {
            direction: TransferDirection::Upload,
            files,
            bytes,
            elapsed: Duration::from_secs(2),
            avg_bps: bytes / 2,
            last_filename: "anh.jpg".to_string(),
            current: None,
        }
    }

    fn send(state: &mut AppState, event: BackendEvent) {
        state.reduce(Action::Backend(event));
    }

    fn activity(id: u64, activity: DeviceActivity) -> BackendEvent {
        BackendEvent::DeviceActivity {
            id: DeviceId(id),
            activity,
        }
    }

    #[test]
    fn disconnected_device_is_kept_and_marked_offline() {
        let mut s = running_state();
        send(&mut s, BackendEvent::DeviceConnected(phone(1, 34)));
        assert_eq!(s.connections.count(), 1);
        assert!(s.connections.live(DeviceId(1)).online);

        send(&mut s, BackendEvent::DeviceDisconnected(DeviceId(1)));
        assert_eq!(s.connections.devices.len(), 1, "hàng vẫn được giữ lại");
        assert!(!s.connections.is_empty());
        assert_eq!(
            s.connections.count(),
            0,
            "nhưng không còn tính là đang kết nối"
        );
        assert_eq!(s.connections.count_label(), "0 thiết bị");
        let live = s.connections.live(DeviceId(1));
        assert!(!live.online);
        assert!(live.offline_for().is_some());
    }

    #[test]
    fn same_ip_reconnecting_updates_the_existing_row() {
        let mut s = running_state();
        send(&mut s, BackendEvent::DeviceConnected(phone(1, 34)));
        send(&mut s, BackendEvent::DeviceConnected(phone(2, 50)));
        send(
            &mut s,
            activity(1, DeviceActivity::Finished(info(3, 6_000_000))),
        );
        send(&mut s, BackendEvent::DeviceDisconnected(DeviceId(1)));

        // Cùng IP .34 kết nối lại (kể cả khi backend cấp id khác) → gộp vào hàng cũ.
        send(&mut s, BackendEvent::DeviceConnected(phone(9, 34)));
        assert_eq!(s.connections.devices.len(), 2, "không thêm hàng mới");
        assert_eq!(
            s.connections.devices[0].id,
            DeviceId(9),
            "đưa lên đầu danh sách"
        );
        let live = s.connections.live(DeviceId(9));
        assert!(live.online);
        assert_eq!(live.offline_since, None);
        assert_eq!(
            live.activity,
            DeviceActivity::Finished(info(3, 6_000_000)),
            "giữ tổng kết lần trước cho tới khi có đợt mới"
        );
        assert_eq!(s.connections.count(), 2);
    }

    #[test]
    fn reconnecting_with_the_same_id_keeps_a_single_row() {
        let mut s = running_state();
        send(&mut s, BackendEvent::DeviceConnected(phone(1, 34)));
        send(&mut s, BackendEvent::DeviceDisconnected(DeviceId(1)));
        send(&mut s, BackendEvent::DeviceConnected(phone(1, 34)));
        assert_eq!(s.connections.devices.len(), 1);
        assert!(s.connections.live(DeviceId(1)).online);
    }

    #[test]
    fn activity_is_tracked_per_device_and_survives_disconnect() {
        let mut s = running_state();
        send(&mut s, BackendEvent::DeviceConnected(phone(1, 34)));
        send(&mut s, BackendEvent::DeviceConnected(phone(2, 50)));

        send(
            &mut s,
            activity(1, DeviceActivity::Active(info(1, 1_000_000))),
        );
        assert!(matches!(
            s.connections.live(DeviceId(1)).activity,
            DeviceActivity::Active(_)
        ));
        assert_eq!(
            s.connections.live(DeviceId(2)).activity,
            DeviceActivity::Idle
        );

        // Tổng kết cuối đến ngay trước lúc ngắt (đúng thứ tự backend phát).
        send(
            &mut s,
            activity(1, DeviceActivity::Finished(info(1, 1_000_000))),
        );
        send(&mut s, BackendEvent::DeviceDisconnected(DeviceId(1)));
        assert_eq!(
            s.connections.live(DeviceId(1)).activity,
            DeviceActivity::Finished(info(1, 1_000_000))
        );
    }

    #[test]
    fn disconnecting_clears_a_stale_active_state() {
        let mut s = running_state();
        send(&mut s, BackendEvent::DeviceConnected(phone(1, 34)));
        send(&mut s, activity(1, DeviceActivity::Active(info(0, 500))));
        send(&mut s, BackendEvent::DeviceDisconnected(DeviceId(1)));
        assert_eq!(
            s.connections.live(DeviceId(1)).activity,
            DeviceActivity::Idle
        );

        // "Đang truyền" đến muộn sau khi đã ngắt → bỏ qua.
        send(&mut s, activity(1, DeviceActivity::Active(info(0, 900))));
        assert_eq!(
            s.connections.live(DeviceId(1)).activity,
            DeviceActivity::Idle
        );
    }

    #[test]
    fn activity_for_unknown_devices_or_stopped_server_is_ignored() {
        let mut s = running_state();
        send(&mut s, activity(77, DeviceActivity::Finished(info(1, 10))));
        assert!(s.connections.is_empty());

        send(&mut s, BackendEvent::DeviceConnected(phone(1, 34)));
        s.reduce(Action::ToggleServer);
        send(&mut s, BackendEvent::ServerStopped { reason: None });
        send(&mut s, activity(1, DeviceActivity::Finished(info(5, 50))));
        assert_eq!(
            s.connections.live(DeviceId(1)).activity,
            DeviceActivity::Idle
        );
    }

    #[test]
    fn stopping_the_server_keeps_rows_but_marks_everything_offline() {
        let mut s = running_state();
        send(&mut s, BackendEvent::DeviceConnected(phone(1, 34)));
        send(&mut s, BackendEvent::DeviceConnected(phone(2, 50)));
        send(
            &mut s,
            activity(2, DeviceActivity::Finished(info(4, 8_000_000))),
        );

        s.reduce(Action::ToggleServer); // → Stopping
        send(&mut s, BackendEvent::ServerStopped { reason: None });

        assert_eq!(s.connections.devices.len(), 2, "giữ lại danh sách thiết bị");
        assert_eq!(s.connections.count(), 0);
        assert!(!s.connections.is_online(DeviceId(1)));
        assert!(!s.connections.is_online(DeviceId(2)));
        assert_eq!(
            s.connections.live(DeviceId(2)).activity,
            DeviceActivity::Finished(info(4, 8_000_000)),
            "dòng tổng kết vẫn còn"
        );
    }

    #[test]
    fn failed_start_does_not_wipe_the_history() {
        let mut s = running_state();
        send(&mut s, BackendEvent::DeviceConnected(phone(1, 34)));
        s.reduce(Action::ToggleServer);
        send(&mut s, BackendEvent::ServerStopped { reason: None });

        s.reduce(Action::ToggleServer); // Stopped → Starting
        send(
            &mut s,
            BackendEvent::ServerStartFailed("cổng bận".to_string()),
        );
        assert_eq!(s.connections.devices.len(), 1);
        assert_eq!(s.connections.count(), 0);
    }
}
