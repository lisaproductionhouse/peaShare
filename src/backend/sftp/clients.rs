//! Dữ liệu dùng chung giữa các phiên SSH/SFTP và phần còn lại của backend: danh sách phiên
//! (`ClientInfo`), tiến trình từng file, đợt truyền đang gộp (`PendingBatch`) và tác vụ quét
//! chốt tổng kết. Mã chuyển nguyên từ bản EGUI (`server.rs`); phần hiển thị theo thiết bị/IP nằm
//! ở `tracker.rs`.
//!
//! Mỗi PHIÊN SSH đã đăng nhập có một `ClientInfo` riêng. Một thiết bị (một địa chỉ IP) có thể
//! mở nhiều phiên cùng lúc; việc gom theo IP do `tracker.rs` làm khi báo lên giao diện.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Instant, SystemTime};

use crate::model::Credentials;

/// Hướng truyền dữ liệu — dùng chung kiểu với model để không phải chuyển đổi qua lại.
pub use crate::model::TransferDirection;

/// Thư mục gốc dùng chung giữa GUI (ghi) và SFTP server (đọc).
pub type SharedRoot = Arc<RwLock<PathBuf>>;

/// Tài khoản đăng nhập dùng chung giữa GUI (đọc/ghi khi người dùng đổi) và SFTP server
/// (đọc ở mỗi lượt xác thực) — đổi tài khoản trong GUI có hiệu lực ngay, không cần khởi
/// động lại server, y hệt cơ chế đổi thư mục chia sẻ.
pub type SharedCredentials = Arc<RwLock<Credentials>>;

/// Danh sách thiết bị đang kết nối (đã đăng nhập thành công), dùng chung giữa GUI (chỉ
/// đọc để hiển thị) và SFTP server (thêm/xoá khi có kết nối mới/đóng).
pub type ConnectedClients = Arc<Mutex<Vec<ClientInfo>>>;

/// Thông tin một thiết bị đang kết nối, hiển thị trên GUI.
#[derive(Debug, Clone)]
pub struct ClientInfo {
    pub id: u64,
    pub addr: String,
    /// Giữ nguyên từ bản EGUI; giao diện GPUI hiển thị theo thiết bị nên không đọc trường này.
    #[allow(dead_code)]
    pub connected_at: SystemTime,
    /// `None` khi đang kết nối. Đặt giá trị khi thiết bị ngắt kết nối — KHÔNG xoá khỏi
    /// danh sách ngay lập tức (xem `Drop for SshSession`), để tổng kết đợt truyền cuối
    /// (`last_completed`) còn cơ hội hiển thị trên GUI dù thiết bị đã ngắt kết nối ngay
    /// sau khi truyền xong (rất phổ biến — nhiều app SFTP đóng kết nối ngay khi xong
    /// việc). Bị dọn khỏi danh sách sau một khoảng thời gian (xem `prune_disconnected`).
    pub disconnected_at: Option<SystemTime>,
    /// Các file đang truyền dở trên thiết bị này (có thể nhiều file cùng lúc nếu app
    /// trên điện thoại truyền song song). Cập nhật trực tiếp bởi `SftpHandler`.
    pub active_transfers: Vec<TransferProgress>,
    /// Số file đã truyền xong (tính từ lúc kết nối) — tăng mỗi khi một file đóng lại.
    pub files_completed: u32,
    /// Số file trong thư mục ĐIỆN THOẠI VỪA XEM GẦN NHẤT (đếm lúc liệt kê thư mục) —
    /// dùng làm ƯỚC TÍNH "tổng số file" khi hiển thị "đã chuyển X/Y file". Đây là suy
    /// đoán hợp lý (điện thoại thường liệt kê thư mục ngay trước khi copy toàn bộ), NHƯNG
    /// không phải con số chắc chắn — SFTP không có khái niệm "một đợt copy N file", nên
    /// không thể biết chính xác 100%. Sẽ SAI nếu người dùng chỉ copy một phần, hoặc chỉ
    /// xem mà không copy.
    pub batch_total_hint: Option<usize>,
    /// Số file đã xong TÍNH TỪ lúc có `batch_total_hint` gần nhất (reset về 0 mỗi khi
    /// điện thoại liệt kê một thư mục mới).
    pub batch_completed: u32,
    /// Tổng kết ĐỢT TRUYỀN GẦN NHẤT đã xong (1 file lẻ, hoặc cả loạt file liên tiếp
    /// không có khoảng dừng) — giữ lại hiển thị trên GUI thay vì biến mất hoàn toàn khi
    /// truyền xong, để biết tốc độ trung bình + thời gian đã mất. Bị GHI ĐÈ khi có đợt
    /// truyền tiếp theo hoàn tất.
    pub last_completed: Option<TransferSummary>,
    /// Đợt truyền đang "treo" — còn chờ xem có file mới đến trong khoảng ngắn sắp tới
    /// hay không (để gộp chung 1 tổng kết cho cả loạt, kiểu copy cả thư mục) trước khi
    /// thật sự chốt vào `last_completed`. Dọn định kỳ bởi tác vụ nền (xem
    /// `sweep_stale_batches`) — KHÔNG dùng trực tiếp trên GUI.
    pub pending_batch: Option<PendingBatch>,
}

/// Đợt truyền đang tích luỹ, chưa chốt — xem `ClientInfo::pending_batch`.
#[derive(Debug, Clone)]
pub struct PendingBatch {
    pub started_at: Instant,
    /// Cập nhật mỗi khi có file đóng lại — tác vụ quét định kỳ dựa vào đây để biết đợt
    /// này đã "im hơi" đủ lâu (không có file mới) hay chưa, trước khi chốt tổng kết.
    pub last_activity_at: Instant,
    pub bytes: u64,
    pub files: u32,
    pub last_filename: String,
    pub direction: TransferDirection,
}

impl PendingBatch {
    pub fn into_summary(self) -> TransferSummary {
        TransferSummary {
            file_count: self.files,
            total_bytes: self.bytes,
            duration: self.last_activity_at.duration_since(self.started_at),
            last_filename: self.last_filename,
            direction: self.direction,
            completed_at: self.last_activity_at,
        }
    }
}

/// Khoảng dừng tối đa giữa lúc một file đóng lại và file TIẾP THEO mở ra để vẫn coi là
/// CÙNG một đợt truyền — copy cả thư mục thường không có khoảng dừng dài giữa các file,
/// nên 3 giây là đủ rộng rãi để gộp đúng mà vẫn chốt tổng kết kịp thời khi người dùng
/// thật sự đã dừng lại.
pub const BATCH_GAP_THRESHOLD: std::time::Duration = std::time::Duration::from_secs(3);

/// Tổng kết một đợt truyền đã hoàn tất — 1 file lẻ (nếu không có file nào khác truyền
/// liên tiếp ngay sau), hoặc gộp nhiều file nếu điện thoại truyền một loạt liên tục
/// (không có khoảng dừng giữa các file, kiểu copy cả thư mục).
#[derive(Debug, Clone)]
pub struct TransferSummary {
    pub file_count: u32,
    pub total_bytes: u64,
    pub duration: std::time::Duration,
    /// Tên file — nếu chỉ có 1 file thì là tên file đó; nếu nhiều file thì là tên file
    /// CUỐI CÙNG trong đợt (chỉ dùng khi cần gợi ý, GUI ưu tiên hiện số lượng khi >1).
    pub last_filename: String,
    pub direction: TransferDirection,
    /// Thời điểm file cuối cùng của đợt đóng lại. Dùng để biết đợt nào MỚI HƠN khi một thiết bị
    /// có nhiều phiên cùng lúc (xem `tracker.rs`).
    pub completed_at: Instant,
}

impl TransferSummary {
    /// Tốc độ trung bình (byte/giây) của cả đợt truyền này.
    pub fn avg_speed_bps(&self) -> f64 {
        let secs = self.duration.as_secs_f64();
        if secs > 0.0 {
            self.total_bytes as f64 / secs
        } else {
            0.0
        }
    }
}

/// Tiến trình một file đang truyền — hiển thị thanh tiến trình trên GUI.
#[derive(Debug, Clone)]
pub struct TransferProgress {
    pub handle: String,
    pub filename: String,
    pub direction: TransferDirection,
    pub bytes_done: u64,
    /// `None` nếu không xác định được tổng dung lượng trước (thường gặp khi điện thoại
    /// TẢI LÊN mà không báo trước kích thước file) — khi đó GUI chỉ hiện số byte đã
    /// truyền thay vì phần trăm.
    /// Giữ nguyên từ bản EGUI (có sẵn nếu sau này muốn hiện phần trăm từng file).
    #[allow(dead_code)]
    pub bytes_total: Option<u64>,
    /// Tốc độ hiện tại (byte/giây), đã làm mượt bằng trung bình động — tránh nhảy số
    /// giật cục giữa các lần đọc/ghi liên tiếp cách nhau rất ngắn.
    pub speed_bps: f64,
    /// Nội bộ — mốc thời gian & số byte ở lần đo tốc độ gần nhất, để tính tốc độ tức thời
    /// ở lần cập nhật kế tiếp. GUI không cần dùng trực tiếp hai trường này.
    pub last_sample_at: std::time::Instant,
    pub last_sample_bytes: u64,
}

/// Thời gian giữ lại một PHIÊN đã ngắt kết nối trong danh sách phiên. Hàng hiển thị của thiết
/// bị giữ suốt phiên chạy app (do `tracker.rs`), nên con số này chỉ để danh sách phiên không
/// phình to vô hạn.
const DISCONNECTED_RETENTION: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// Dọn khỏi danh sách những phiên đã ngắt kết nối quá lâu — gọi mỗi khi có kết nối mới tới và
/// định kỳ trong lúc server chạy (đủ thường xuyên để danh sách không phình to qua nhiều ngày).
pub(super) fn prune_disconnected(clients: &ConnectedClients) {
    if let Ok(mut list) = clients.lock() {
        list.retain(|c| match c.disconnected_at {
            Some(t) => t.elapsed().unwrap_or_default() < DISCONNECTED_RETENTION,
            None => true,
        });
    }
}

/// Chốt các đợt truyền đang "treo" đã im hơi đủ lâu (không có file mới trong khoảng
/// `BATCH_GAP_THRESHOLD`) thành `last_completed` để hiển thị lên GUI. Chạy định kỳ trong
/// một tác vụ nền riêng (xem `run_sftp_server`) — CẦN THIẾT vì `russh_sftp::server::run`
/// tự tách thành tác vụ nền và trả về ngay lập tức, nên không thể chốt tổng kết bằng
/// cách "chờ phiên SFTP kết thúc" như cách làm ban đầu (sẽ luôn tách mỗi file thành một
/// tổng kết riêng thay vì gộp cả loạt file liên tiếp thành một).
pub(super) fn sweep_stale_batches(clients: &ConnectedClients) {
    if let Ok(mut list) = clients.lock() {
        for c in list.iter_mut() {
            // QUAN TRỌNG: chỉ chốt khi KHÔNG còn file nào đang truyền dở. Nếu chỉ dựa vào
            // "đã bao lâu kể từ lần hoạt động cuối" mà bỏ qua điều kiện này, một file LỚN
            // (mất hơn `BATCH_GAP_THRESHOLD` để truyền xong) sẽ bị chốt tổng kết SAI ngay
            // giữa chừng — vì `last_activity_at` chỉ cập nhật lúc mở/đóng file, không hề
            // nhúc nhích trong suốt quá trình đọc/ghi của MỘT file đang mở.
            let is_stale = c.active_transfers.is_empty()
                && c.pending_batch
                    .as_ref()
                    .is_some_and(|b| b.last_activity_at.elapsed() >= BATCH_GAP_THRESHOLD);
            if is_stale {
                if let Some(batch) = c.pending_batch.take() {
                    c.last_completed = Some(batch.into_summary());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_client(
        active_transfers: Vec<TransferProgress>,
        pending_batch: Option<PendingBatch>,
    ) -> ClientInfo {
        ClientInfo {
            id: 1,
            addr: "test-peer".to_string(),
            connected_at: SystemTime::now(),
            disconnected_at: None,
            active_transfers,
            files_completed: 0,
            batch_total_hint: None,
            batch_completed: 0,
            last_completed: None,
            pending_batch,
        }
    }

    fn stale_pending_batch(files: u32, bytes: u64) -> PendingBatch {
        // "started_at"/"last_activity_at" cách đây LÂU hơn ngưỡng — mô phỏng đúng tình
        // huống của lỗi đã sửa: nếu KHÔNG kiểm tra active_transfers, đây sẽ luôn bị coi
        // là "im hơi đủ lâu" bất kể có file nào đang truyền dở hay không.
        let long_ago = Instant::now() - (BATCH_GAP_THRESHOLD + std::time::Duration::from_secs(5));
        PendingBatch {
            started_at: long_ago,
            last_activity_at: long_ago,
            bytes,
            files,
            last_filename: "big_file.bin".to_string(),
            direction: TransferDirection::Download,
        }
    }

    /// Đây chính là bài test cho lỗi đã sửa: một file LỚN vẫn đang truyền dở (còn trong
    /// `active_transfers`) nhưng `pending_batch` đã "im hơi" quá ngưỡng thời gian (vì nó
    /// chỉ được cập nhật lúc MỞ file, không nhúc nhích trong lúc đọc/ghi) — trước khi sửa,
    /// sweep sẽ chốt tổng kết SAI (file_count=0, tức là "chưa xong file nào") ngay giữa
    /// chừng. Sau khi sửa, sweep PHẢI bỏ qua vì còn file đang truyền.
    #[test]
    fn sweep_does_not_finalize_while_a_large_transfer_is_still_active() {
        let ongoing = TransferProgress {
            handle: "h1".to_string(),
            filename: "big_file.bin".to_string(),
            direction: TransferDirection::Download,
            bytes_done: 50_000_000,
            bytes_total: Some(2_000_000_000),
            speed_bps: 20_000_000.0,
            last_sample_at: Instant::now(),
            last_sample_bytes: 50_000_000,
        };
        let clients: ConnectedClients = Arc::new(Mutex::new(vec![make_client(
            vec![ongoing],
            Some(stale_pending_batch(0, 0)),
        )]));

        sweep_stale_batches(&clients);

        let list = clients.lock().unwrap();
        assert!(
            list[0].pending_batch.is_some(),
            "BUG: đợt truyền bị chốt tổng kết trong khi file lớn vẫn đang truyền dở!"
        );
        assert!(
            list[0].last_completed.is_none(),
            "BUG: không được có tổng kết khi transfer chưa xong"
        );
    }

    /// Trường hợp NGƯỢC LẠI: không còn file nào đang truyền, và đã im hơi đủ lâu — PHẢI
    /// chốt tổng kết bình thường (đảm bảo chỗ sửa không làm sweep ngừng hoạt động luôn).
    #[test]
    fn sweep_finalizes_when_truly_idle_and_stale() {
        let clients: ConnectedClients = Arc::new(Mutex::new(vec![make_client(
            vec![],
            Some(stale_pending_batch(3, 12_000_000)),
        )]));

        sweep_stale_batches(&clients);

        let list = clients.lock().unwrap();
        assert!(
            list[0].pending_batch.is_none(),
            "Phải chốt tổng kết khi đã im hơi đủ lâu và không còn file nào đang truyền"
        );
        let done = list[0].last_completed.as_ref().expect("phải có tổng kết");
        assert_eq!(done.file_count, 3);
        assert_eq!(done.total_bytes, 12_000_000);
    }

    /// Đợt truyền còn "mới" (chưa quá ngưỡng thời gian) — chưa nên chốt, để còn cơ hội
    /// gộp thêm file tiếp theo nếu nó đến ngay sau đó.
    #[test]
    fn sweep_does_not_finalize_a_recent_batch() {
        let recent = PendingBatch {
            started_at: Instant::now(),
            last_activity_at: Instant::now(),
            bytes: 1000,
            files: 1,
            last_filename: "a.txt".to_string(),
            direction: TransferDirection::Upload,
        };
        let clients: ConnectedClients =
            Arc::new(Mutex::new(vec![make_client(vec![], Some(recent))]));

        sweep_stale_batches(&clients);

        let list = clients.lock().unwrap();
        assert!(
            list[0].pending_batch.is_some(),
            "Chưa nên chốt khi đợt truyền còn mới"
        );
    }
}
