//! Sinh mật khẩu ngẫu nhiên.
//!
//! Hàm thuần: nguồn ngẫu nhiên được **truyền vào** (`fill`) thay vì gọi trực tiếp hệ điều hành.
//! Store truyền vào bộ sinh số ngẫu nhiên an toàn của hệ điều hành; test truyền vào một bộ giả
//! lập có thể đoán trước.

/// 56 ký tự, đã bỏ các ký tự dễ nhầm khi đọc/gõ lại trên điện thoại: `I`, `O`, `l`, `o`, `0`, `1`.
pub const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789";

/// Sinh mật khẩu gồm `length` ký tự từ [`ALPHABET`].
///
/// `fill` phải ghi byte ngẫu nhiên vào toàn bộ bộ đệm được đưa cho nó. Các byte lệch (lớn hơn
/// bội số lớn nhất của độ dài bảng ký tự) bị bỏ để mỗi ký tự có xác suất bằng nhau.
pub fn generate(length: usize, fill: &mut dyn FnMut(&mut [u8])) -> String {
    let alphabet_len = ALPHABET.len();
    let limit = (256 / alphabet_len) * alphabet_len;

    let mut out = String::with_capacity(length);
    let mut buf = [0u8; 32];
    while out.len() < length {
        fill(&mut buf);
        for &byte in buf.iter() {
            if usize::from(byte) < limit {
                out.push(char::from(ALPHABET[usize::from(byte) % alphabet_len]));
                if out.len() == length {
                    break;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_requested_length_using_only_alphabet_chars() {
        let mut counter = 0u8;
        let mut fill = |buf: &mut [u8]| {
            for byte in buf.iter_mut() {
                *byte = counter;
                counter = counter.wrapping_add(7);
            }
        };
        let password = generate(12, &mut fill);
        assert_eq!(password.len(), 12);
        assert!(password.bytes().all(|byte| ALPHABET.contains(&byte)));
    }

    #[test]
    fn skips_biased_bytes() {
        let mut calls = 0;
        let mut fill = |buf: &mut [u8]| {
            calls += 1;
            // Hai lần đầu toàn byte lệch (0xFF) → phải bị bỏ; sau đó toàn 0x00 → ký tự đầu bảng.
            let value = if calls <= 2 { 0xFF } else { 0x00 };
            buf.fill(value);
        };
        let password = generate(5, &mut fill);
        assert_eq!(password, "AAAAA");
        assert!(calls >= 3);
    }

    #[test]
    fn zero_length_returns_empty_string_without_calling_fill() {
        let mut called = false;
        let mut fill = |_buf: &mut [u8]| called = true;
        assert_eq!(generate(0, &mut fill), "");
        assert!(!called);
    }
}
