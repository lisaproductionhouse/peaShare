//! Gom các PHIÊN SSH (`ClientInfo`) theo địa chỉ IP thành "thiết bị" và dịch sự thay đổi thành
//! `BackendEvent` cho giao diện.
//!
//! Lõi theo dõi truyền tải (mã chuyển từ bản EGUI) ghi nhận theo từng phiên. Giao diện GPUI lại
//! hiển thị theo thiết bị: một địa chỉ IP là một hàng, dù thiết bị mở một hay nhiều phiên cùng lúc
//! (nhiều app SFTP mở song song vài kết nối). Module này là phần "chiếu" từ phiên sang thiết bị;
//! nó không sửa dữ liệu phiên nên không ảnh hưởng tới lõi.
//!
//! Hàm [`DeviceTracker::tick`] là hàm thuần (nhận ảnh chụp danh sách phiên + thời điểm hiện tại,
//! trả về danh sách sự kiện) nên test được mà không cần mạng hay luồng.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Instant;

use crate::model::{
    BackendEvent, ConnectedDevice, CurrentFile, DeviceActivity, DeviceId, DeviceKind,
    TransferDirection, TransferInfo,
};

use super::clients::{ClientInfo, TransferProgress, TransferSummary};

pub(super) struct DeviceTracker {
    next_id: u64,
    devices: BTreeMap<Ipv4Addr, Record>,
}

/// Những gì giao diện đang biết về một thiết bị (một địa chỉ IP).
struct Record {
    id: DeviceId,
    /// Giao diện đã có hàng cho thiết bị này chưa (đã nhận `DeviceConnected` ít nhất một lần).
    announced: bool,
    /// Giao diện đang coi thiết bị là "đang kết nối".
    online: bool,
    /// Hoạt động truyền tải đã báo cho giao diện gần nhất.
    reported: DeviceActivity,
    /// Tổng kết đợt truyền mới nhất đã quan sát được, kèm thời điểm hoàn tất để so sánh. Giữ ở
    /// đây (không chỉ dựa vào danh sách phiên) vì phiên cũ có thể bị dọn khỏi danh sách.
    last_done: Option<(Instant, TransferInfo)>,
}

impl Record {
    fn new(id: DeviceId) -> Self {
        Self {
            id,
            announced: false,
            online: false,
            reported: DeviceActivity::Idle,
            last_done: None,
        }
    }
}

impl DeviceTracker {
    pub(super) fn new() -> Self {
        Self {
            next_id: 1,
            devices: BTreeMap::new(),
        }
    }

    /// So khớp ảnh chụp danh sách phiên với những gì giao diện đã biết và trả về sự kiện cần phát.
    ///
    /// Thứ tự trong một thiết bị: `DeviceConnected` → `DeviceActivity` → `DeviceDisconnected`, để
    /// tổng kết cuối cùng luôn đến TRƯỚC khi thiết bị bị đánh dấu đã ngắt.
    pub(super) fn tick(&mut self, sessions: &[ClientInfo], now: Instant) -> Vec<BackendEvent> {
        let mut groups: BTreeMap<Ipv4Addr, Vec<&ClientInfo>> = BTreeMap::new();
        for session in sessions {
            if let Some(ip) = peer_ipv4(&session.addr) {
                groups.entry(ip).or_default().push(session);
            }
        }
        // Phiên cũ nhất trước: giúp việc chọn "file đang truyền" để hiển thị luôn ổn định.
        for group in groups.values_mut() {
            group.sort_by_key(|session| session.id);
        }

        let mut events = Vec::new();

        for (ip, group) in &groups {
            let record = match self.devices.entry(*ip) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => {
                    let id = DeviceId(self.next_id);
                    self.next_id += 1;
                    entry.insert(Record::new(id))
                }
            };

            let online = group
                .iter()
                .any(|session| session.disconnected_at.is_none());

            // 1) Ghi nhớ tổng kết đợt truyền mới nhất (bỏ qua đợt rỗng: 0 file).
            for session in group {
                if let Some(done) = &session.last_completed {
                    let is_newer = record
                        .last_done
                        .as_ref()
                        .map_or(true, |(at, _)| done.completed_at > *at);
                    if done.file_count > 0 && is_newer {
                        record.last_done = Some((done.completed_at, summary_info(done)));
                    }
                }
            }

            // 2) Hoạt động hiện tại: đang truyền > tổng kết gần nhất > chưa truyền gì.
            let activity = match active_info(group, now) {
                Some(info) => DeviceActivity::Active(info),
                None => match &record.last_done {
                    Some((_, info)) => DeviceActivity::Finished(info.clone()),
                    None => DeviceActivity::Idle,
                },
            };

            // 3) Sự kiện. Thiết bị chưa có hàng (kể cả khi vào rồi ra trong chưa đầy một nhịp)
            //    hoặc vừa kết nối lại thì phải báo "đã kết nối" trước.
            if !record.announced || (online && !record.online) {
                record.announced = true;
                record.online = true;
                events.push(BackendEvent::DeviceConnected(ConnectedDevice {
                    id: record.id,
                    name: ip.to_string(),
                    ip: *ip,
                    kind: DeviceKind::Unknown,
                    connected_at: now,
                }));
            }
            if activity != record.reported {
                record.reported = activity.clone();
                events.push(BackendEvent::DeviceActivity {
                    id: record.id,
                    activity,
                });
            }
            if !online && record.online {
                record.online = false;
                events.push(BackendEvent::DeviceDisconnected(record.id));
            }
        }

        // Thiết bị không còn phiên nào trong danh sách (đã bị dọn) mà giao diện vẫn coi là đang
        // kết nối: đánh dấu ngắt. Thường không xảy ra vì phiên đã ngắt được giữ lại một lúc.
        for (ip, record) in self.devices.iter_mut() {
            if !groups.contains_key(ip) && record.online {
                record.online = false;
                events.push(BackendEvent::DeviceDisconnected(record.id));
            }
        }

        events
    }

    /// Đánh dấu mọi thiết bị đã ngắt (khi server dừng hẳn), phát `DeviceDisconnected` cho những
    /// thiết bị giao diện còn coi là đang kết nối.
    pub(super) fn close_all(&mut self) -> Vec<BackendEvent> {
        let mut events = Vec::new();
        for record in self.devices.values_mut() {
            if record.online {
                record.online = false;
                events.push(BackendEvent::DeviceDisconnected(record.id));
            }
        }
        events
    }
}

/// Địa chỉ IPv4 của đầu bên kia từ chuỗi `ip:cổng` ghi trong `ClientInfo::addr`.
fn peer_ipv4(addr: &str) -> Option<Ipv4Addr> {
    match addr.parse::<SocketAddr>().ok()?.ip() {
        IpAddr::V4(v4) => Some(v4),
        IpAddr::V6(v6) => v6.to_ipv4_mapped(),
    }
}

fn summary_info(done: &TransferSummary) -> TransferInfo {
    TransferInfo {
        direction: done.direction,
        files: done.file_count,
        bytes: done.total_bytes,
        elapsed: done.duration,
        avg_bps: done.avg_speed_bps() as u64,
        last_filename: done.last_filename.clone(),
        current: None,
    }
}

/// Số liệu đợt truyền đang diễn ra của một thiết bị, gộp từ MỌI phiên của nó; `None` nếu không có
/// phiên nào đang truyền hoặc còn đợt "treo" chờ chốt.
///
/// `current` là file đang mở lâu nhất của phiên cũ nhất (ổn định, không nhảy qua lại giữa các file
/// đang truyền song song) kèm số file khác đang mở; `None` khi tạm không có file nào đang mở.
///
/// Khi còn file đang mở, thời gian tính tới hiện tại. Khi đã đóng hết file mà đợt chưa chốt (đợi
/// thêm file kế tiếp trong `BATCH_GAP_THRESHOLD`), thời gian dừng ở lần hoạt động cuối — nhờ đó tốc
/// độ trung bình không tụt dần trong lúc chờ và khớp đúng với dòng tổng kết ngay sau đó.
fn active_info(group: &[&ClientInfo], now: Instant) -> Option<TransferInfo> {
    let mut busy = false;
    let mut transferring = false;
    let mut bytes: u64 = 0;
    let mut files: u32 = 0;
    let mut started: Option<Instant> = None;
    let mut last_activity: Option<Instant> = None;
    let mut first_batch: Option<(Instant, TransferDirection)> = None;
    let mut newest_batch: Option<(Instant, &str)> = None;
    let mut open_files: u32 = 0;
    let mut first_open: Option<&TransferProgress> = None;

    for session in group {
        for transfer in &session.active_transfers {
            busy = true;
            transferring = true;
            bytes += transfer.bytes_done;
            open_files += 1;
            first_open.get_or_insert(transfer);
        }
        if let Some(batch) = &session.pending_batch {
            busy = true;
            bytes += batch.bytes;
            files += batch.files;
            started = Some(started.map_or(batch.started_at, |at| at.min(batch.started_at)));
            last_activity = Some(
                last_activity.map_or(batch.last_activity_at, |at| at.max(batch.last_activity_at)),
            );
            if first_batch.map_or(true, |(at, _)| batch.started_at < at) {
                first_batch = Some((batch.started_at, batch.direction));
            }
            if newest_batch.map_or(true, |(at, _)| batch.last_activity_at >= at) {
                newest_batch = Some((batch.last_activity_at, batch.last_filename.as_str()));
            }
        }
    }

    if !busy {
        return None;
    }

    let started = started.unwrap_or(now);
    let end = if transferring {
        now
    } else {
        last_activity.unwrap_or(now)
    };
    let elapsed = end.saturating_duration_since(started);
    let secs = elapsed.as_secs_f64();
    let avg_bps = if secs > 0.0 {
        (bytes as f64 / secs) as u64
    } else {
        0
    };

    // Nhãn "đang nhận/đang gửi" theo file ĐANG chạy; khi tạm không có file nào mở thì theo đợt
    // (hướng của file đầu tiên trong đợt, như bản EGUI).
    let direction = first_open
        .map(|transfer| transfer.direction)
        .or(first_batch.map(|(_, direction)| direction))
        .unwrap_or(TransferDirection::Upload);
    let last_filename = newest_batch
        .map(|(_, name)| name)
        .or(first_open.map(|transfer| transfer.filename.as_str()))
        .unwrap_or_default()
        .to_string();
    let current = first_open.map(|transfer| CurrentFile {
        name: transfer.filename.clone(),
        done: transfer.bytes_done,
        total: transfer.bytes_total,
        others: open_files - 1,
    });

    Some(TransferInfo {
        direction,
        files,
        bytes,
        elapsed,
        avg_bps,
        last_filename,
        current,
    })
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::super::clients::{PendingBatch, TransferProgress};
    use super::*;

    fn session(id: u64, addr: &str) -> ClientInfo {
        ClientInfo {
            id,
            addr: addr.to_string(),
            connected_at: SystemTime::now(),
            disconnected_at: None,
            active_transfers: Vec::new(),
            files_completed: 0,
            batch_total_hint: None,
            batch_completed: 0,
            last_completed: None,
            pending_batch: None,
        }
    }

    fn offline(mut s: ClientInfo) -> ClientInfo {
        s.disconnected_at = Some(SystemTime::now());
        s
    }

    fn transfer(bytes_done: u64, direction: TransferDirection) -> TransferProgress {
        TransferProgress {
            handle: "h1".to_string(),
            filename: "video.mp4".to_string(),
            direction,
            bytes_done,
            bytes_total: None,
            speed_bps: 0.0,
            last_sample_at: Instant::now(),
            last_sample_bytes: bytes_done,
        }
    }

    fn file(
        name: &str,
        bytes_done: u64,
        bytes_total: Option<u64>,
        direction: TransferDirection,
    ) -> TransferProgress {
        TransferProgress {
            filename: name.to_string(),
            bytes_total,
            ..transfer(bytes_done, direction)
        }
    }

    fn batch(
        started_at: Instant,
        last_activity_at: Instant,
        bytes: u64,
        files: u32,
    ) -> PendingBatch {
        PendingBatch {
            started_at,
            last_activity_at,
            bytes,
            files,
            last_filename: "anh.jpg".to_string(),
            direction: TransferDirection::Upload,
        }
    }

    fn summary(files: u32, bytes: u64, secs: u64, completed_at: Instant) -> TransferSummary {
        TransferSummary {
            file_count: files,
            total_bytes: bytes,
            duration: Duration::from_secs(secs),
            last_filename: "anh.jpg".to_string(),
            direction: TransferDirection::Upload,
            completed_at,
        }
    }

    fn connected(events: &[BackendEvent]) -> Vec<&ConnectedDevice> {
        events
            .iter()
            .filter_map(|e| match e {
                BackendEvent::DeviceConnected(device) => Some(device),
                _ => None,
            })
            .collect()
    }

    fn activities(events: &[BackendEvent]) -> Vec<&DeviceActivity> {
        events
            .iter()
            .filter_map(|e| match e {
                BackendEvent::DeviceActivity { activity, .. } => Some(activity),
                _ => None,
            })
            .collect()
    }

    fn disconnected(events: &[BackendEvent]) -> Vec<DeviceId> {
        events
            .iter()
            .filter_map(|e| match e {
                BackendEvent::DeviceDisconnected(id) => Some(*id),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn first_session_announces_one_device_named_after_its_ip() {
        let mut tracker = DeviceTracker::new();
        let now = Instant::now();
        let events = tracker.tick(&[session(1, "192.168.2.34:51000")], now);

        assert_eq!(events.len(), 1);
        let devices = connected(&events);
        assert_eq!(devices[0].ip, Ipv4Addr::new(192, 168, 2, 34));
        assert_eq!(devices[0].name, "192.168.2.34");
        assert_eq!(devices[0].kind, DeviceKind::Unknown);
    }

    #[test]
    fn unchanged_state_emits_nothing() {
        let mut tracker = DeviceTracker::new();
        let sessions = [session(1, "192.168.2.34:51000")];
        let now = Instant::now();
        assert_eq!(tracker.tick(&sessions, now).len(), 1);
        assert!(tracker.tick(&sessions, now).is_empty());
        assert!(tracker.tick(&sessions, now).is_empty());
    }

    #[test]
    fn sessions_from_the_same_ip_share_one_device() {
        let mut tracker = DeviceTracker::new();
        let now = Instant::now();
        let first = tracker.tick(&[session(1, "192.168.2.34:51000")], now);
        let second = tracker.tick(
            &[
                session(1, "192.168.2.34:51000"),
                session(2, "192.168.2.34:51001"),
            ],
            now,
        );
        assert_eq!(connected(&first).len(), 1);
        assert!(
            second.is_empty(),
            "phiên thứ hai của cùng IP không tạo thiết bị mới: {second:?}"
        );
    }

    #[test]
    fn different_ips_are_different_devices() {
        let mut tracker = DeviceTracker::new();
        let events = tracker.tick(
            &[
                session(1, "192.168.2.34:51000"),
                session(2, "192.168.2.50:40000"),
            ],
            Instant::now(),
        );
        let devices = connected(&events);
        assert_eq!(devices.len(), 2);
        assert_ne!(devices[0].id, devices[1].id);
    }

    #[test]
    fn device_goes_offline_only_when_all_its_sessions_are_gone() {
        let mut tracker = DeviceTracker::new();
        let now = Instant::now();
        tracker.tick(
            &[
                session(1, "192.168.2.34:51000"),
                session(2, "192.168.2.34:51001"),
            ],
            now,
        );

        // Một phiên ngắt, phiên còn lại vẫn mở → vẫn là đang kết nối.
        let events = tracker.tick(
            &[
                offline(session(1, "192.168.2.34:51000")),
                session(2, "192.168.2.34:51001"),
            ],
            now,
        );
        assert!(events.is_empty(), "{events:?}");

        // Cả hai cùng ngắt → mới đánh dấu đã ngắt.
        let events = tracker.tick(
            &[
                offline(session(1, "192.168.2.34:51000")),
                offline(session(2, "192.168.2.34:51001")),
            ],
            now,
        );
        assert_eq!(disconnected(&events).len(), 1);
    }

    #[test]
    fn reconnect_reuses_the_same_device_id() {
        let mut tracker = DeviceTracker::new();
        let now = Instant::now();
        let first = tracker.tick(&[session(1, "192.168.2.34:51000")], now);
        let id = connected(&first)[0].id;

        tracker.tick(&[offline(session(1, "192.168.2.34:51000"))], now);

        // Phiên mới (cổng nguồn khác) từ cùng IP.
        let again = tracker.tick(
            &[
                offline(session(1, "192.168.2.34:51000")),
                session(2, "192.168.2.34:52222"),
            ],
            now,
        );
        let devices = connected(&again);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].id, id, "cùng IP phải giữ nguyên id thiết bị");
    }

    #[test]
    fn quick_connect_and_disconnect_still_leaves_a_row() {
        let mut tracker = DeviceTracker::new();
        // Phiên vào rồi ra trong chưa đầy một nhịp: lần đầu tracker thấy nó đã ngắt.
        let events = tracker.tick(&[offline(session(1, "192.168.2.34:51000"))], Instant::now());
        assert_eq!(connected(&events).len(), 1, "phải báo đã kết nối trước");
        assert_eq!(disconnected(&events).len(), 1, "rồi mới báo đã ngắt");
        assert!(matches!(events[0], BackendEvent::DeviceConnected(_)));
        assert!(matches!(events[1], BackendEvent::DeviceDisconnected(_)));
    }

    #[test]
    fn peers_that_are_not_ipv4_socket_addresses_are_ignored() {
        let mut tracker = DeviceTracker::new();
        let events = tracker.tick(
            &[session(1, "?"), session(2, "test-peer"), session(3, "")],
            Instant::now(),
        );
        assert!(events.is_empty());
        assert_eq!(
            peer_ipv4("[::ffff:10.0.0.9]:22"),
            Some(Ipv4Addr::new(10, 0, 0, 9))
        );
        assert_eq!(peer_ipv4("[2001:db8::1]:22"), None);
    }

    #[test]
    fn active_transfers_and_batches_are_summed_across_sessions() {
        let mut tracker = DeviceTracker::new();
        let start = Instant::now();
        let now = start + Duration::from_secs(4);

        let mut a = session(1, "192.168.2.34:51000");
        a.pending_batch = Some(batch(start, start + Duration::from_secs(1), 2_000_000, 2));
        a.active_transfers = vec![transfer(1_000_000, TransferDirection::Upload)];
        let mut b = session(2, "192.168.2.34:51001");
        b.active_transfers = vec![transfer(1_000_000, TransferDirection::Upload)];
        b.pending_batch = Some(batch(
            start + Duration::from_secs(1),
            start + Duration::from_secs(2),
            0,
            0,
        ));

        let events = tracker.tick(&[a, b], now);
        let activities = activities(&events);
        assert_eq!(activities.len(), 1);
        let DeviceActivity::Active(info) = activities[0] else {
            panic!("phải là đang truyền: {:?}", activities[0]);
        };
        assert_eq!(
            info.bytes, 4_000_000,
            "2 MB đã xong + 1 MB + 1 MB đang truyền"
        );
        assert_eq!(info.files, 2);
        assert_eq!(
            info.elapsed,
            Duration::from_secs(4),
            "đang mở file → tính tới hiện tại"
        );
        assert_eq!(info.avg_bps, 1_000_000);
        assert_eq!(info.direction, TransferDirection::Upload);
        assert_eq!(
            info.current,
            Some(CurrentFile {
                name: "video.mp4".to_string(),
                done: 1_000_000,
                total: None,
                others: 1,
            }),
            "hai phiên, mỗi phiên một file đang mở → hiện file của phiên cũ nhất, kèm 1 file khác"
        );
    }

    #[test]
    fn settling_batch_keeps_frozen_numbers() {
        let mut tracker = DeviceTracker::new();
        let start = Instant::now();
        let mut s = session(1, "192.168.2.34:51000");
        s.pending_batch = Some(batch(start, start + Duration::from_secs(2), 8_000_000, 3));

        // Đã đóng hết file; càng về sau thời gian càng trôi nhưng số liệu không được đổi.
        let first = tracker.tick(std::slice::from_ref(&s), start + Duration::from_secs(2));
        let later = tracker.tick(
            std::slice::from_ref(&s),
            start + Duration::from_millis(4_500),
        );
        let DeviceActivity::Active(info) = activities(&first)[0] else {
            panic!("phải là đang truyền");
        };
        assert_eq!(info.elapsed, Duration::from_secs(2));
        assert_eq!(info.avg_bps, 4_000_000);
        assert_eq!(info.current, None, "không còn file nào đang mở");
        assert!(
            later.is_empty(),
            "không đổi gì thì không phát sự kiện: {later:?}"
        );
    }

    #[test]
    fn finishing_a_batch_reports_the_summary() {
        let mut tracker = DeviceTracker::new();
        let start = Instant::now();
        let mut s = session(1, "192.168.2.34:51000");
        s.pending_batch = Some(batch(start, start + Duration::from_secs(2), 8_000_000, 3));
        tracker.tick(std::slice::from_ref(&s), start + Duration::from_secs(2));

        // Tác vụ quét chốt đợt: pending_batch → last_completed.
        s.pending_batch = None;
        s.last_completed = Some(summary(3, 8_000_000, 2, start + Duration::from_secs(2)));
        let events = tracker.tick(std::slice::from_ref(&s), start + Duration::from_secs(6));
        let activities = activities(&events);
        assert_eq!(activities.len(), 1);
        let DeviceActivity::Finished(info) = activities[0] else {
            panic!("phải là đã xong: {:?}", activities[0]);
        };
        assert_eq!(info.files, 3);
        assert_eq!(info.bytes, 8_000_000);
        assert_eq!(info.avg_bps, 4_000_000);
        assert_eq!(info.elapsed, Duration::from_secs(2));
    }

    #[test]
    fn final_summary_is_reported_before_the_disconnect() {
        let mut tracker = DeviceTracker::new();
        let start = Instant::now();
        let mut s = session(1, "192.168.2.34:51000");
        s.pending_batch = Some(batch(start, start + Duration::from_secs(1), 1_000, 1));
        tracker.tick(std::slice::from_ref(&s), start + Duration::from_secs(1));

        // Ngắt kết nối ngay sau khi truyền xong: `Drop` chốt đợt đang treo tức thì.
        s = offline(s);
        s.pending_batch = None;
        s.last_completed = Some(summary(1, 1_000, 1, start + Duration::from_secs(1)));
        let events = tracker.tick(std::slice::from_ref(&s), start + Duration::from_secs(1));
        assert!(
            matches!(events[0], BackendEvent::DeviceActivity { .. }),
            "{events:?}"
        );
        assert!(
            matches!(events[1], BackendEvent::DeviceDisconnected(_)),
            "{events:?}"
        );
    }

    #[test]
    fn empty_summaries_from_interrupted_transfers_are_ignored() {
        let mut tracker = DeviceTracker::new();
        let start = Instant::now();
        let mut s = offline(session(1, "192.168.2.34:51000"));
        // Phiên bị cắt giữa chừng: đợt được chốt nhưng chưa xong file nào.
        s.last_completed = Some(summary(0, 0, 0, start));
        let events = tracker.tick(std::slice::from_ref(&s), start);
        assert!(activities(&events).is_empty(), "{events:?}");
    }

    #[test]
    fn newest_summary_wins_across_sessions_and_survives_pruning() {
        let mut tracker = DeviceTracker::new();
        let start = Instant::now();
        let mut older = offline(session(1, "192.168.2.34:51000"));
        older.last_completed = Some(summary(1, 100, 1, start));
        let mut newer = offline(session(2, "192.168.2.34:51001"));
        newer.last_completed = Some(summary(5, 5_000, 1, start + Duration::from_secs(10)));

        let events = tracker.tick(&[older, newer], start + Duration::from_secs(20));
        let DeviceActivity::Finished(info) = activities(&events)[0] else {
            panic!("phải là đã xong");
        };
        assert_eq!(info.files, 5, "đợt mới hơn thắng");

        // Phiên cũ bị dọn khỏi danh sách; thiết bị vẫn nhớ tổng kết, không phát lại gì.
        assert!(tracker
            .tick(&[], start + Duration::from_secs(30))
            .is_empty());
        let reconnect = tracker.tick(
            &[session(3, "192.168.2.34:52000")],
            start + Duration::from_secs(40),
        );
        assert_eq!(connected(&reconnect).len(), 1);
        assert!(
            activities(&reconnect).is_empty(),
            "tổng kết cũ vẫn là Finished như giao diện đang giữ: {reconnect:?}"
        );
    }

    #[test]
    fn current_file_is_the_oldest_open_file_with_its_progress() {
        let mut tracker = DeviceTracker::new();
        let start = Instant::now();
        let mut older = session(1, "192.168.2.34:51000");
        older.active_transfers = vec![file(
            "video.mp4",
            45_000_000,
            Some(120_000_000),
            TransferDirection::Download,
        )];
        older.pending_batch = Some(batch(start, start, 0, 0));
        let mut newer = session(2, "192.168.2.34:51001");
        newer.active_transfers = vec![
            file("anh.jpg", 10, Some(100), TransferDirection::Download),
            file("nhac.mp3", 5, None, TransferDirection::Download),
        ];
        newer.pending_batch = Some(batch(start, start, 0, 0));

        // Đưa vào theo thứ tự ngược: việc chọn không được phụ thuộc thứ tự trong danh sách.
        let events = tracker.tick(&[newer, older], start + Duration::from_secs(1));
        let DeviceActivity::Active(info) = activities(&events)[0] else {
            panic!("phải là đang truyền");
        };
        assert_eq!(
            info.current,
            Some(CurrentFile {
                name: "video.mp4".to_string(),
                done: 45_000_000,
                total: Some(120_000_000),
                others: 2,
            })
        );
        assert_eq!(
            info.direction,
            TransferDirection::Download,
            "nhãn đang nhận/gửi theo file đang chạy, dù đợt bắt đầu bằng một lần tải lên"
        );
    }

    #[test]
    fn current_file_progress_updates_are_reported_and_total_may_be_unknown() {
        let mut tracker = DeviceTracker::new();
        let start = Instant::now();
        let mut s = session(1, "192.168.2.34:51000");
        s.pending_batch = Some(batch(start, start, 0, 0));
        s.active_transfers = vec![file("clip.mov", 1_000, None, TransferDirection::Upload)];
        let first = tracker.tick(std::slice::from_ref(&s), start + Duration::from_secs(1));
        let DeviceActivity::Active(info) = activities(&first)[0] else {
            panic!("phải là đang truyền");
        };
        assert_eq!(
            info.current,
            Some(CurrentFile {
                name: "clip.mov".to_string(),
                done: 1_000,
                total: None,
                others: 0,
            }),
            "tải lên không báo trước kích thước → chưa biết tổng"
        );

        // Cùng một file nhưng đã truyền thêm → phải phát sự kiện mới (số liệu đổi).
        s.active_transfers[0].bytes_done = 9_000;
        let second = tracker.tick(std::slice::from_ref(&s), start + Duration::from_secs(2));
        let DeviceActivity::Active(info) = activities(&second)[0] else {
            panic!("phải là đang truyền");
        };
        assert_eq!(info.current.as_ref().map(|c| c.done), Some(9_000));
    }

    #[test]
    fn current_file_disappears_between_files_but_the_batch_stays_active() {
        let mut tracker = DeviceTracker::new();
        let start = Instant::now();
        let mut s = session(1, "192.168.2.34:51000");
        s.pending_batch = Some(batch(start, start, 0, 0));
        s.active_transfers = vec![file("a.jpg", 10, Some(20), TransferDirection::Upload)];
        tracker.tick(std::slice::from_ref(&s), start + Duration::from_secs(1));

        // File đã đóng, file kế tiếp chưa mở: vẫn đang trong đợt nhưng không có file hiện hành.
        s.active_transfers.clear();
        s.pending_batch = Some(batch(start, start + Duration::from_secs(1), 20, 1));
        let events = tracker.tick(
            std::slice::from_ref(&s),
            start + Duration::from_millis(1_500),
        );
        let DeviceActivity::Active(info) = activities(&events)[0] else {
            panic!("đợt vẫn đang mở");
        };
        assert_eq!(info.current, None);
        assert_eq!(info.files, 1);
    }

    #[test]
    fn sessions_vanishing_while_online_mark_the_device_offline() {
        let mut tracker = DeviceTracker::new();
        let now = Instant::now();
        tracker.tick(&[session(1, "192.168.2.34:51000")], now);
        let events = tracker.tick(&[], now);
        assert_eq!(disconnected(&events).len(), 1);
        assert!(tracker.tick(&[], now).is_empty());
    }

    #[test]
    fn close_all_disconnects_only_online_devices() {
        let mut tracker = DeviceTracker::new();
        let now = Instant::now();
        tracker.tick(
            &[
                session(1, "192.168.2.34:51000"),
                offline(session(2, "192.168.2.50:40000")),
            ],
            now,
        );
        let events = tracker.close_all();
        assert_eq!(
            disconnected(&events).len(),
            1,
            "thiết bị .50 đã ngắt từ trước"
        );
        assert!(tracker.close_all().is_empty());
    }
}
