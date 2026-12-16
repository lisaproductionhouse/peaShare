//! Dữ liệu khởi tạo THẬT lúc mở app: IP LAN của máy, tài khoản/thư mục chia sẻ/cổng đã lưu ở
//! lần chạy trước, và đường dẫn file log trong `data/`. Thay cho dữ liệu giả lập của
//! `model::mock::initial_state`.
//!
//! Tính một lần duy nhất cho cả tiến trình ([`bootstrap`]) để `initial_state()` (dựng state ban
//! đầu) và `SftpBackend::new` (dựng lõi) dùng chung cùng một kết quả, và các thông báo lỗi (ví dụ
//! không ghi được `data/`) chỉ phát ra đúng một lần.

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rand::RngCore;

use crate::model::account::{DEFAULT_USERNAME, GENERATED_PASSWORD_LEN};
use crate::model::mock::default_shared_folder;
use crate::model::password;
use crate::model::server::DEFAULT_PORT;
use crate::model::{Credentials, ToastKind};

use super::{filelog, netinfo, storage};

/// Thông báo lúc khởi động, hiện bằng toast khi cửa sổ đã mở.
pub type Notices = Vec<(ToastKind, String)>;

pub struct Bootstrap {
    pub data_dir: PathBuf,
    /// `false` nếu không tạo/ghi được thư mục `data/` (thiếu quyền ghi).
    pub data_dir_ok: bool,
    pub host: Ipv4Addr,
    pub credentials: Credentials,
    pub shared_folder: PathBuf,
    pub port: u16,
    pub log_path: PathBuf,
    pub notices: Notices,
}

/// Thiết lập đã lưu từ lần chạy trước (hoặc mặc định ở lần đầu).
#[derive(Debug, PartialEq, Eq)]
pub(super) struct SavedSettings {
    pub credentials: Credentials,
    pub shared_folder: PathBuf,
    pub port: u16,
}

static BOOTSTRAP: OnceLock<Bootstrap> = OnceLock::new();

pub fn bootstrap() -> &'static Bootstrap {
    BOOTSTRAP.get_or_init(load)
}

fn load() -> Bootstrap {
    let mut notices = Notices::new();

    let data_dir = storage::data_dir_path();
    let data_dir_ok = match storage::ensure_data_dir() {
        Ok(_) => true,
        Err(message) => {
            notices.push((ToastKind::Error, message));
            false
        }
    };
    let log_path = data_dir.join(storage::LOG_FILE_NAME);

    // Logger sớm nhất có thể để ghi lại cả những gì xảy ra lúc khởi động.
    if data_dir_ok {
        if let Err(message) = filelog::init(&log_path) {
            notices.push((ToastKind::Warning, message));
        }
    }

    let host = netinfo::detect_lan_ipv4().unwrap_or_else(|| {
        notices.push((
            ToastKind::Warning,
            "Không tìm thấy địa chỉ IP trong mạng LAN. Hãy kiểm tra kết nối Wi-Fi/mạng."
                .to_string(),
        ));
        Ipv4Addr::LOCALHOST
    });

    let saved = load_saved_settings(data_dir_ok.then_some(data_dir.as_path()), &mut notices);

    Bootstrap {
        data_dir,
        data_dir_ok,
        host,
        credentials: saved.credentials,
        shared_folder: saved.shared_folder,
        port: saved.port,
        log_path,
        notices,
    }
}

/// Đọc thiết lập đã lưu trong `dir`. Lần chạy đầu (chưa có file) hoặc file hỏng thì tạo tài
/// khoản mới (`user` + mật khẩu ngẫu nhiên) và lưu lại ngay, để mật khẩu hiển thị trên giao diện
/// luôn khớp với mật khẩu đã lưu. `dir = None` nghĩa là thư mục dữ liệu không dùng được: mọi
/// thứ chỉ nằm trong bộ nhớ.
pub(super) fn load_saved_settings(dir: Option<&Path>, notices: &mut Notices) -> SavedSettings {
    let mut loaded = None;
    if let Some(dir) = dir {
        match storage::load_credentials(dir) {
            Ok(found) => loaded = found,
            Err(message) => {
                log::warn!(target: "app", "{message}");
                notices.push((
                    ToastKind::Warning,
                    format!("{message} Đã tạo tài khoản mới."),
                ));
            }
        }
    }

    let credentials = loaded.unwrap_or_else(|| {
        let fresh = fresh_credentials();
        if let Some(dir) = dir {
            if let Err(message) = storage::save_credentials(dir, &fresh) {
                notices.push((ToastKind::Error, message));
            }
        }
        fresh
    });

    let shared_folder = dir
        .and_then(storage::load_last_folder)
        .unwrap_or_else(default_shared_folder);
    let port = dir.and_then(storage::load_port).unwrap_or(DEFAULT_PORT);

    SavedSettings {
        credentials,
        shared_folder,
        port,
    }
}

/// Tài khoản lần đầu: tên đăng nhập mặc định của giao diện + mật khẩu ngẫu nhiên (cùng bộ sinh với
/// nút "Tạo mật khẩu" trên giao diện), không dùng mật khẩu cố định mà ai trong LAN cũng đoán được.
fn fresh_credentials() -> Credentials {
    let mut rng = rand::thread_rng();
    Credentials {
        username: DEFAULT_USERNAME.to_string(),
        password: password::generate(GENERATED_PASSWORD_LEN, &mut |buf| rng.fill_bytes(buf)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::account::{validate_password, validate_username};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "peashare-bootstrap-test-{}-{name}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn first_run_creates_a_valid_random_account_and_saves_it() {
        let tmp = TempDir::new("first-run");
        let mut notices = Notices::new();
        let settings = load_saved_settings(Some(&tmp.0), &mut notices);

        assert!(
            notices.is_empty(),
            "lần chạy đầu không phải điều đáng báo: {notices:?}"
        );
        assert_eq!(settings.credentials.username, DEFAULT_USERNAME);
        assert_eq!(
            settings.credentials.password.chars().count(),
            GENERATED_PASSWORD_LEN
        );
        assert!(validate_username(&settings.credentials.username).is_ok());
        assert!(validate_password(&settings.credentials.password).is_ok());
        assert_ne!(settings.credentials.password, "88888888");
        assert_eq!(settings.port, DEFAULT_PORT);
        assert_eq!(settings.shared_folder, default_shared_folder());

        // Lần sau khôi phục đúng tài khoản đã sinh, không sinh lại.
        let mut notices = Notices::new();
        let again = load_saved_settings(Some(&tmp.0), &mut notices);
        assert_eq!(again.credentials, settings.credentials);
        assert!(notices.is_empty());
    }

    #[test]
    fn restores_account_folder_and_port_from_the_previous_run() {
        let tmp = TempDir::new("restore");
        let shared = tmp.0.join("tai lieu");
        std::fs::create_dir_all(&shared).unwrap();
        let saved = Credentials {
            username: "alice".to_string(),
            password: "mat-khau-cua-alice".to_string(),
        };
        storage::save_credentials(&tmp.0, &saved).unwrap();
        storage::save_last_folder(&tmp.0, &shared).unwrap();
        storage::save_port(&tmp.0, 8022).unwrap();

        let mut notices = Notices::new();
        let settings = load_saved_settings(Some(&tmp.0), &mut notices);
        assert_eq!(
            settings,
            SavedSettings {
                credentials: saved,
                shared_folder: shared,
                port: 8022,
            }
        );
        assert!(notices.is_empty());
    }

    #[test]
    fn a_broken_account_file_is_replaced_and_reported() {
        let tmp = TempDir::new("broken");
        std::fs::write(tmp.0.join("credentials.txt"), "chi-mot-dong").unwrap();

        let mut notices = Notices::new();
        let settings = load_saved_settings(Some(&tmp.0), &mut notices);
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].0, ToastKind::Warning);
        assert!(validate_password(&settings.credentials.password).is_ok());
        // Tài khoản mới đã được lưu đè lên file hỏng.
        assert_eq!(
            storage::load_credentials(&tmp.0),
            Ok(Some(settings.credentials))
        );
    }

    #[test]
    fn unusable_data_dir_still_yields_working_in_memory_settings() {
        let mut notices = Notices::new();
        let settings = load_saved_settings(None, &mut notices);
        assert!(
            notices.is_empty(),
            "thông báo thiếu quyền ghi do `load()` phát, không phải ở đây"
        );
        assert!(validate_password(&settings.credentials.password).is_ok());
        assert_eq!(settings.port, DEFAULT_PORT);
    }
}
