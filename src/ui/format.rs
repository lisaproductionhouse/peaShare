//! Định dạng chữ hiển thị. Toàn hàm thuần nên có test.

use std::time::Duration;

use crate::model::{CurrentFile, DeviceActivity, TransferDirection, TransferInfo};

/// Rút gọn ở giữa khi `text` dài hơn `max_chars` ký tự (đếm theo ký tự, không theo byte).
///
/// Giữ lại phần đầu (ổ đĩa, thư mục gốc) và phần cuối (tên thư mục quan trọng nhất), thay đoạn
/// giữa bằng dấu "…". Kết quả luôn có đúng `max_chars` ký tự khi bị cắt.
pub fn middle_ellipsis(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars || max_chars < 5 {
        return text.to_string();
    }
    let keep = max_chars - 1; // chừa 1 ký tự cho dấu "…"
    let tail = keep / 2;
    let head = keep - tail;

    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(chars[chars.len() - tail..].iter());
    out
}

/// "vừa xong", "45 giây trước", "3 phút trước", "2 giờ trước", "5 ngày trước".
pub fn elapsed_vi(elapsed: Duration) -> String {
    let secs = elapsed.as_secs();
    match secs {
        0..=9 => "vừa xong".to_string(),
        10..=59 => format!("{secs} giây trước"),
        60..=3599 => format!("{} phút trước", secs / 60),
        3600..=86_399 => format!("{} giờ trước", secs / 3600),
        _ => format!("{} ngày trước", secs / 86_400),
    }
}

/// Dung lượng dễ đọc: "512 B", "1,5 KB", "12,0 MB", "3,2 GB" (đơn vị 1024, một chữ số thập phân,
/// dấu phẩy thập phân theo tiếng Việt).
pub fn bytes_vi(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    // 1023,96 KB làm tròn thành "1024,0 KB" → đổi lên đơn vị kế tiếp cho đẹp.
    if (value * 10.0).round() / 10.0 >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit]).replace('.', ",")
}

/// Tốc độ dễ đọc, ví dụ "8,7 MB/s".
pub fn speed_vi(bytes_per_sec: u64) -> String {
    format!("{}/s", bytes_vi(bytes_per_sec))
}

/// Khoảng thời gian dễ đọc: "dưới 0,1 giây", "1,4 giây", "2 phút 05 giây", "1 giờ 03 phút".
pub fn duration_vi(duration: Duration) -> String {
    let secs = duration.as_secs_f64();
    if secs < 0.1 {
        return "dưới 0,1 giây".to_string();
    }
    if secs < 60.0 {
        return format!("{secs:.1} giây").replace('.', ",");
    }
    let total = duration.as_secs();
    if total < 3600 {
        return format!("{} phút {:02} giây", total / 60, total % 60);
    }
    format!("{} giờ {:02} phút", total / 3600, (total % 3600) / 60)
}

/// Dòng trạng thái truyền tải của một thiết bị (gộp mọi phiên của cùng một IP), hoặc `None` khi
/// thiết bị chưa truyền gì. Tính từ phía máy tính: thiết bị gửi lên = "nhận", thiết bị tải xuống =
/// "gửi".
///
/// * đang truyền: `Đang nhận · 3 file xong · 8,2 MB · TB 12,4 MB/s`
/// * đã xong, 1 file: `Đã gửi anh.jpg — 2,3 MB trong 0,3 giây (TB 7,9 MB/s)`
/// * đã xong, nhiều file: `Đã nhận 3 file — 12,0 MB trong 1,4 giây (TB 8,7 MB/s)`
pub fn transfer_line_vi(activity: &DeviceActivity) -> Option<String> {
    match activity {
        DeviceActivity::Idle => None,
        DeviceActivity::Active(info) => {
            let verb = match info.direction {
                TransferDirection::Upload => "Đang nhận",
                TransferDirection::Download => "Đang gửi",
            };
            let mut line = verb.to_string();
            if info.files > 0 {
                line.push_str(&format!(" · {} file xong", info.files));
            }
            line.push_str(&format!(" · {}", bytes_vi(info.bytes)));
            if info.avg_bps > 0 {
                line.push_str(&format!(" · TB {}", speed_vi(info.avg_bps)));
            }
            Some(line)
        }
        DeviceActivity::Finished(info) => Some(finished_line(info)),
    }
}

/// Dòng "file đang truyền" của một thiết bị: tên file, dung lượng đã truyền / tổng (nếu biết) và số
/// file khác đang truyền cùng lúc. `None` khi thiết bị không đang truyền, hoặc tạm không có file
/// nào đang mở (giữa hai file, hoặc lúc chờ chốt đợt).
///
/// * `video.mp4 — 45,2 MB / 120,0 MB`
/// * `video.mp4 — 45,2 MB` (chưa biết tổng: client tải lên không báo trước kích thước)
/// * `video.mp4 — 45,2 MB / 120,0 MB (+2 file khác)`
pub fn current_file_line_vi(activity: &DeviceActivity) -> Option<String> {
    let DeviceActivity::Active(info) = activity else {
        return None;
    };
    Some(current_file_text(info.current.as_ref()?))
}

fn current_file_text(current: &CurrentFile) -> String {
    let mut line = format!(
        "{} — {}",
        middle_ellipsis(&current.name, 32),
        bytes_vi(current.done)
    );
    // Tổng nhỏ hơn số đã truyền (client ghi vượt kích thước đã báo) thì không hiện, tránh số vô lý.
    if let Some(total) = current.total.filter(|total| *total >= current.done) {
        line.push_str(&format!(" / {}", bytes_vi(total)));
    }
    if current.others > 0 {
        line.push_str(&format!(" (+{} file khác)", current.others));
    }
    line
}

fn finished_line(info: &TransferInfo) -> String {
    let verb = match info.direction {
        TransferDirection::Upload => "Đã nhận",
        TransferDirection::Download => "Đã gửi",
    };
    let what = if info.files == 1 {
        middle_ellipsis(&info.last_filename, 28)
    } else {
        format!("{} file", info.files)
    };
    let mut line = format!(
        "{verb} {what} — {} trong {}",
        bytes_vi(info.bytes),
        duration_vi(info.elapsed)
    );
    if info.avg_bps > 0 {
        line.push_str(&format!(" (TB {})", speed_vi(info.avg_bps)));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(
        direction: TransferDirection,
        files: u32,
        bytes: u64,
        millis: u64,
        avg: u64,
    ) -> TransferInfo {
        TransferInfo {
            direction,
            files,
            bytes,
            elapsed: Duration::from_millis(millis),
            avg_bps: avg,
            last_filename: "anh-du-lich-da-lat.jpg".to_string(),
            current: None,
        }
    }

    fn with_current(
        mut info: TransferInfo,
        name: &str,
        done: u64,
        total: Option<u64>,
        others: u32,
    ) -> TransferInfo {
        info.current = Some(CurrentFile {
            name: name.to_string(),
            done,
            total,
            others,
        });
        info
    }

    #[test]
    fn byte_sizes_use_vietnamese_decimals() {
        assert_eq!(bytes_vi(0), "0 B");
        assert_eq!(bytes_vi(512), "512 B");
        assert_eq!(bytes_vi(1023), "1023 B");
        assert_eq!(bytes_vi(1024), "1,0 KB");
        assert_eq!(bytes_vi(1536), "1,5 KB");
        assert_eq!(bytes_vi(12 * 1024 * 1024), "12,0 MB");
        assert_eq!(bytes_vi(3 * 1024 * 1024 * 1024), "3,0 GB");
        // Làm tròn sát ngưỡng thì nhảy lên đơn vị kế tiếp thay vì "1024,0 KB".
        assert_eq!(bytes_vi(1024 * 1024 - 1), "1,0 MB");
    }

    #[test]
    fn speeds_and_durations() {
        assert_eq!(speed_vi(9 * 1024 * 1024), "9,0 MB/s");
        assert_eq!(duration_vi(Duration::from_millis(30)), "dưới 0,1 giây");
        assert_eq!(duration_vi(Duration::from_millis(1_400)), "1,4 giây");
        assert_eq!(duration_vi(Duration::from_secs(59)), "59,0 giây");
        assert_eq!(duration_vi(Duration::from_secs(125)), "2 phút 05 giây");
        assert_eq!(
            duration_vi(Duration::from_secs(3 * 3600 + 7 * 60 + 9)),
            "3 giờ 07 phút"
        );
    }

    #[test]
    fn idle_devices_have_no_transfer_line() {
        assert_eq!(transfer_line_vi(&DeviceActivity::Idle), None);
    }

    #[test]
    fn active_line_shows_direction_size_and_average_speed() {
        let upload = info(
            TransferDirection::Upload,
            0,
            8 * 1024 * 1024,
            700,
            12 * 1024 * 1024,
        );
        assert_eq!(
            transfer_line_vi(&DeviceActivity::Active(upload)).unwrap(),
            "Đang nhận · 8,0 MB · TB 12,0 MB/s"
        );
        let download = info(TransferDirection::Download, 3, 1536, 700, 0);
        assert_eq!(
            transfer_line_vi(&DeviceActivity::Active(download)).unwrap(),
            "Đang gửi · 3 file xong · 1,5 KB",
            "chưa đo được tốc độ thì bỏ phần trung bình"
        );
    }

    #[test]
    fn finished_line_names_a_single_file_and_counts_many() {
        let one = info(
            TransferDirection::Download,
            1,
            2 * 1024 * 1024,
            300,
            7 * 1024 * 1024,
        );
        assert_eq!(
            transfer_line_vi(&DeviceActivity::Finished(one)).unwrap(),
            "Đã gửi anh-du-lich-da-lat.jpg — 2,0 MB trong 0,3 giây (TB 7,0 MB/s)"
        );
        let many = info(
            TransferDirection::Upload,
            3,
            12 * 1024 * 1024,
            1_400,
            8_900_000,
        );
        assert_eq!(
            transfer_line_vi(&DeviceActivity::Finished(many)).unwrap(),
            "Đã nhận 3 file — 12,0 MB trong 1,4 giây (TB 8,5 MB/s)"
        );
    }

    #[test]
    fn current_file_line_shows_done_over_total() {
        let base = info(TransferDirection::Download, 0, 0, 500, 0);
        let mb = 1024 * 1024;
        let line = |current: TransferInfo| current_file_line_vi(&DeviceActivity::Active(current));

        assert_eq!(
            line(with_current(
                base.clone(),
                "video.mp4",
                45 * mb + mb / 4,
                Some(120 * mb),
                0
            )),
            Some("video.mp4 — 45,2 MB / 120,0 MB".to_string())
        );
        assert_eq!(
            line(with_current(base.clone(), "video.mp4", 45 * mb, None, 0)),
            Some("video.mp4 — 45,0 MB".to_string()),
            "chưa biết tổng thì chỉ hiện số đã truyền"
        );
        assert_eq!(
            line(with_current(
                base.clone(),
                "video.mp4",
                0,
                Some(120 * mb),
                0
            )),
            Some("video.mp4 — 0 B / 120,0 MB".to_string())
        );
        assert_eq!(
            line(with_current(
                base.clone(),
                "video.mp4",
                45 * mb,
                Some(120 * mb),
                2
            )),
            Some("video.mp4 — 45,0 MB / 120,0 MB (+2 file khác)".to_string())
        );
        assert_eq!(
            line(with_current(base, "video.mp4", 130 * mb, Some(120 * mb), 0)),
            Some("video.mp4 — 130,0 MB".to_string()),
            "tổng nhỏ hơn số đã truyền thì bỏ phần tổng"
        );
    }

    #[test]
    fn current_file_line_only_exists_while_a_file_is_open() {
        let base = info(TransferDirection::Upload, 3, 1024, 500, 0);
        assert_eq!(
            current_file_line_vi(&DeviceActivity::Active(base.clone())),
            None,
            "giữa hai file"
        );
        assert_eq!(current_file_line_vi(&DeviceActivity::Idle), None);
        let done = with_current(base, "a.jpg", 10, Some(10), 0);
        assert_eq!(
            current_file_line_vi(&DeviceActivity::Finished(done)),
            None,
            "đã xong thì chỉ còn dòng tổng kết"
        );
    }

    #[test]
    fn current_file_name_is_shortened_in_the_middle() {
        let base = info(TransferDirection::Upload, 0, 0, 500, 0);
        let long = "mot-cai-ten-file-rat-rat-dai-khong-the-hien-het-duoc.mp4";
        let text = current_file_line_vi(&DeviceActivity::Active(with_current(
            base, long, 10, None, 0,
        )))
        .unwrap();
        assert!(text.contains('…'), "{text}");
        assert!(text.ends_with(" — 10 B"), "{text}");
        let name = text.split(" — ").next().unwrap();
        assert!(name.chars().count() <= 32, "{name}");
    }

    #[test]
    fn long_file_names_are_shortened() {
        let mut long = info(TransferDirection::Upload, 1, 1024, 200, 0);
        long.last_filename = "mot-cai-ten-file-rat-rat-dai-khong-the-hien-het-duoc.mp4".to_string();
        let line = transfer_line_vi(&DeviceActivity::Finished(long)).unwrap();
        assert!(line.contains('…'), "{line}");
        assert!(line.starts_with("Đã nhận mot-cai-ten"), "{line}");
    }

    #[test]
    fn short_text_is_left_alone() {
        assert_eq!(middle_ellipsis("abc", 10), "abc");
        assert_eq!(middle_ellipsis("abcdefghij", 10), "abcdefghij");
    }

    #[test]
    fn long_text_is_cut_in_the_middle_to_exact_length() {
        assert_eq!(middle_ellipsis("abcdefghij", 7), "abc…hij");
        assert_eq!(middle_ellipsis("abcdefghij", 6), "abc…ij");
    }

    #[test]
    fn counts_characters_not_bytes() {
        // "Ảnh Du lịch 2024" gồm 16 ký tự (Ả và ị là ký tự dựng sẵn).
        let text = "\u{1EA2}nh Du l\u{1ECB}ch 2024";
        assert_eq!(text.chars().count(), 16);
        let cut = middle_ellipsis(text, 9);
        assert_eq!(cut.chars().count(), 9);
        assert!(cut.starts_with("\u{1EA2}nh "));
        assert!(cut.ends_with("2024"));
    }

    #[test]
    fn tiny_limits_do_not_panic() {
        assert_eq!(middle_ellipsis("abcdefghij", 3), "abcdefghij");
        assert_eq!(middle_ellipsis("", 8), "");
    }

    #[test]
    fn elapsed_buckets() {
        assert_eq!(elapsed_vi(Duration::from_secs(3)), "vừa xong");
        assert_eq!(elapsed_vi(Duration::from_secs(10)), "10 giây trước");
        assert_eq!(elapsed_vi(Duration::from_secs(59)), "59 giây trước");
        assert_eq!(elapsed_vi(Duration::from_secs(60)), "1 phút trước");
        assert_eq!(elapsed_vi(Duration::from_secs(3599)), "59 phút trước");
        assert_eq!(elapsed_vi(Duration::from_secs(3600)), "1 giờ trước");
        assert_eq!(elapsed_vi(Duration::from_secs(86_400)), "1 ngày trước");
    }
}
