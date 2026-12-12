//! Dữ liệu khởi tạo giả lập cho giai đoạn làm giao diện.
//!
//! BACKEND-HOOK(initial-data): khi ghép lõi thật, thay các giá trị giả lập dưới đây bằng dữ
//! liệu thật (IP LAN của máy, thư mục chia sẻ lưu từ lần chạy trước, đường dẫn log do lõi ghi).

use std::net::Ipv4Addr;
use std::path::PathBuf;

use super::state::AppState;

/// IP LAN giả lập hiển thị trong địa chỉ `sftp://192.168.2.195:2222`.
pub const MOCK_LAN_HOST: Ipv4Addr = Ipv4Addr::new(192, 168, 2, 195);

/// Tên file log mặc định, nằm cạnh file `peaShare.exe`.
pub const LOG_FILE_NAME: &str = "connection_log.txt";

/// Trạng thái ban đầu của ứng dụng với dữ liệu giả lập.
pub fn initial_state() -> AppState {
    AppState::new(MOCK_LAN_HOST, default_shared_folder(), default_log_path())
}

/// `connection_log.txt` cùng thư mục với file thực thi; nếu không xác định được thì dùng
/// thư mục làm việc hiện tại.
pub fn default_log_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(LOG_FILE_NAME)))
        .unwrap_or_else(|| PathBuf::from(LOG_FILE_NAME))
}

/// Thư mục "Documents" của người dùng; nếu không xác định được thì dùng thư mục làm việc.
pub fn default_shared_folder() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    match home {
        Some(home) => PathBuf::from(home).join("Documents"),
        None => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_state_matches_spec_defaults() {
        let state = initial_state();
        assert_eq!(state.server.url(), "sftp://192.168.2.195:2222");
        assert_eq!(state.account.saved.username, "user");
        assert_eq!(state.account.saved.password, "88888888");
        assert_eq!(state.connections.count(), 0);
        assert!(state.connections.log_path.ends_with(LOG_FILE_NAME));
    }
}
