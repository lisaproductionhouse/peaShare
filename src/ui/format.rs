//! Định dạng chữ hiển thị. Toàn hàm thuần nên có test.

use std::time::Duration;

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

#[cfg(test)]
mod tests {
    use super::*;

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
