//! Logger ghi ra FILE thay vì console — vì bản release ẩn cửa sổ console trên Windows
//! (xem `windows_subsystem = "windows"` trong `main.rs`), nên đây là cách DUY NHẤT để
//! xem được chuyện gì xảy ra mỗi khi có thiết bị thử kết nối vào server: bắt tay SSH có
//! thành công không, thử xác thực bằng phương thức nào, bị từ chối ở bước nào, v.v.
//! Ghi lại cả log nội bộ của thư viện `russh` (dùng crate `log`) nên rất chi tiết.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Kích thước tối đa của file log trước khi tự động cắt bớt — tránh phình to vô hạn nếu
/// app chạy liên tục nhiều ngày/tuần. Khi vượt ngưỡng, giữ lại phần MỚI NHẤT (khoảng nửa
/// dung lượng), bỏ phần cũ.
const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024; // 5 MB

struct FileLogger {
    file: Mutex<std::fs::File>,
    path: PathBuf,
}

impl log::Log for FileLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        // Các thư viện vẽ giao diện (gpui, wgpu, naga, winit...) xả log Debug rất nhiều nhưng
        // gần như không liên quan tới việc chẩn đoán kết nối. Dùng DANH SÁCH CHO PHÉP: chỉ log của
        // chính app và của `russh`/`russh_sftp` được ghi ở mức Debug; mọi nguồn khác chỉ giữ mức
        // Warn trở lên — file log dễ đọc, tập trung vào phần kết nối/SFTP.
        let target = metadata.target();
        let is_ours =
            target == "app" || target.starts_with("russh") || target.starts_with("peashare");
        if is_ours {
            metadata.level() <= log::Level::Debug
        } else {
            metadata.level() <= log::Level::Warn
        }
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let now = chrono_like_timestamp();
        if let Ok(mut f) = self.file.lock() {
            let _ = writeln!(
                f,
                "[{now}] {:<5} {} - {}",
                record.level(),
                record.target(),
                record.args()
            );
            // Kiểm tra kích thước không tốn kém (metadata trên file đang mở) — cắt bớt
            // ngay khi vượt ngưỡng thay vì để phình to không giới hạn.
            if let Ok(meta) = f.metadata() {
                if meta.len() > MAX_LOG_BYTES {
                    drop(f);
                    self.rotate();
                }
            }
        }
    }

    fn flush(&self) {
        if let Ok(mut f) = self.file.lock() {
            let _ = f.flush();
        }
    }
}

impl FileLogger {
    /// Giữ lại nửa SAU (mới nhất) của file log hiện tại, bỏ phần đầu — cách đơn giản để
    /// không phình to vô hạn mà vẫn giữ được lịch sử gần đây để chẩn đoán.
    fn rotate(&self) {
        let Ok(content) = std::fs::read(&self.path) else {
            return;
        };
        let keep_from = content.len().saturating_sub((MAX_LOG_BYTES / 2) as usize);
        // Cắt tại ranh giới dòng gần nhất sau điểm giữ lại, tránh cắt ngang một dòng.
        let keep_from = content[keep_from..]
            .iter()
            .position(|&b| b == b'\n')
            .map(|p| keep_from + p + 1)
            .unwrap_or(keep_from);
        let trimmed = &content[keep_from..];

        if let Ok(mut f) = OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&self.path)
        {
            let _ = f.write_all(b"[... da cat bot phan log cu, chi giu gan day ...]\n");
            let _ = f.write_all(trimmed);
            if let Ok(mut guard) = self.file.lock() {
                *guard = f;
            }
        }
    }
}

/// Định dạng "YYYY-MM-DD HH:MM:SS" theo giờ ĐỊA PHƯƠNG của máy (không phải UTC).
///
/// ĐÃ SỬA: bản trước tự tính tay từ UNIX timestamp, kết quả luôn là giờ UTC dù hiển thị
/// giống hệt giờ địa phương — dễ gây hiểu lầm khi chẩn đoán ("tôi thử kết nối lúc 8 giờ
/// tối nhưng log không thấy dòng nào" trong khi log ghi 13:00 vì lệch múi giờ, ví dụ VN
/// là UTC+7). Dùng `chrono::Local` để lấy đúng giờ theo múi giờ hệ điều hành — không tốn
/// thêm chi phí biên dịch vì `chrono` vốn đã là dependency bắc cầu của `russh-sftp`.
fn chrono_like_timestamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Khởi tạo logger ghi ra file `path` (mặc định `data/connection_log.txt` cạnh file thực thi).
/// Gọi MỘT LẦN khi app khởi động.
pub fn init(path: &Path) -> std::result::Result<(), String> {
    let path = path.to_path_buf();
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("Không mở được file log tại {}: {e}", path.display()))?;

    let logger = FileLogger {
        file: Mutex::new(file),
        path: path.clone(),
    };
    log::set_boxed_logger(Box::new(logger))
        .map_err(|e| format!("Không khởi tạo được logger: {e}"))?;
    log::set_max_level(log::LevelFilter::Debug);

    log::info!(target: "app", "================= App khởi động =================");
    Ok(())
}
