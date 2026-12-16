//! Lưu trữ "portable": host-key, tài khoản, thư mục chia sẻ gần nhất, cổng và file log đều nằm
//! trong thư mục `data/` đặt CẠNH file thực thi (không dùng `%APPDATA%`/`~/.config`). Copy cả
//! thư mục chứa file .exe sang máy khác/USB là mang theo đủ cấu hình, không để lại rác trong thư
//! mục hệ thống, và gỡ app chỉ cần xoá thư mục đó.
//!
//! Mọi hàm đọc/ghi nhận `dir` làm tham số (thay vì tự suy ra) để test được bằng thư mục tạm;
//! chỉ [`data_dir_path`] / [`ensure_data_dir`] biết vị trí file thực thi.
//!
//! Định dạng file giữ tương thích với bản EGUI: `credentials.txt` gồm hai dòng
//! `tên đăng nhập` / `mật khẩu`, `last_folder.txt` chứa đường dẫn, host-key ở dạng OpenSSH.

use std::io::Write;
use std::path::{Path, PathBuf};

use russh::keys::ssh_key::LineEnding;
use russh::keys::{Algorithm, PrivateKey};

use crate::model::account::{validate_password, validate_username};
use crate::model::server::parse_port;
use crate::model::Credentials;

pub const DATA_DIR_NAME: &str = "data";
pub const LOG_FILE_NAME: &str = "connection_log.txt";
const CREDENTIALS_FILE: &str = "credentials.txt";
const LAST_FOLDER_FILE: &str = "last_folder.txt";
const PORT_FILE: &str = "port.txt";
const HOST_KEY_ED25519_FILE: &str = "host_key_ed25519";
const HOST_KEY_RSA_FILE: &str = "host_key_rsa";

/// Đường dẫn thư mục dữ liệu `<thư mục chứa file thực thi>/data` (không tạo thư mục).
pub fn data_dir_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(DATA_DIR_NAME)))
        .unwrap_or_else(|| PathBuf::from(DATA_DIR_NAME))
}

/// Tạo (nếu chưa có) và trả về thư mục dữ liệu. Báo lỗi rõ ràng, kèm hướng dẫn, khi không đủ
/// quyền ghi — thường gặp khi app đặt trong thư mục cần quyền quản trị (vd Program Files).
pub fn ensure_data_dir() -> Result<PathBuf, String> {
    let dir = data_dir_path();
    std::fs::create_dir_all(&dir).map_err(|e| {
        format!(
            "Không thể tạo thư mục dữ liệu {}: {e}. Nếu app đang đặt trong thư mục cần quyền \
             quản trị (vd Program Files), hãy chuyển sang thư mục khác (Desktop, Documents...) \
             rồi mở lại.",
            dir.display()
        )
    })?;
    Ok(dir)
}

// ── Ghi file an toàn ─────────────────────────────────────────────────────────

/// Ghi qua file tạm rồi đổi tên, để mất điện giữa chừng không làm hỏng file cũ. `private = true`
/// đặt quyền 0600 trên Unix (file chứa mật khẩu). Nếu đổi tên thất bại (ví dụ phần mềm diệt
/// virus đang giữ file đích trên Windows) thì ghi thẳng vào file đích.
fn write_atomic(path: &Path, contents: &[u8], private: bool) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    let written = (|| {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        if private {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        #[cfg(not(unix))]
        let _ = private;
        let mut file = options.open(&tmp)?;
        file.write_all(contents)?;
        file.sync_all()
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) => {
            let direct = std::fs::write(path, contents);
            let _ = std::fs::remove_file(&tmp);
            direct
        }
    }
}

fn io_error(action: &str, path: &Path, error: std::io::Error) -> String {
    format!("{action} {}: {error}", path.display())
}

// ── Tài khoản ────────────────────────────────────────────────────────────────

fn encode_credentials(credentials: &Credentials) -> String {
    format!("{}\n{}\n", credentials.username, credentials.password)
}

/// Đọc nội dung `credentials.txt`. Chỉ bỏ dấu xuống dòng ở cuối mỗi dòng, KHÔNG `trim` mật khẩu
/// (quy tắc của giao diện cho phép khoảng trắng trong mật khẩu).
fn decode_credentials(text: &str) -> Option<Credentials> {
    let (user_line, rest) = text.split_once('\n')?;
    let username = user_line.strip_suffix('\r').unwrap_or(user_line);
    let password_line = rest.split_once('\n').map_or(rest, |(first, _)| first);
    let password = password_line.strip_suffix('\r').unwrap_or(password_line);
    Some(Credentials {
        username: username.to_string(),
        password: password.to_string(),
    })
}

/// Tải tài khoản đã lưu. `Ok(None)` nếu chưa có file; `Err` nếu file hỏng hoặc không hợp lệ
/// theo quy tắc của giao diện (để nơi gọi tạo tài khoản mới và báo cho người dùng).
pub fn load_credentials(dir: &Path) -> Result<Option<Credentials>, String> {
    let path = dir.join(CREDENTIALS_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_error("Không đọc được tài khoản đã lưu tại", &path, e)),
    };
    let credentials = decode_credentials(&text).ok_or_else(|| {
        format!(
            "File tài khoản {} không đúng định dạng (cần 2 dòng).",
            path.display()
        )
    })?;
    validate_username(&credentials.username)
        .map_err(|e| format!("Tên đăng nhập trong {} không hợp lệ: {e}.", path.display()))?;
    validate_password(&credentials.password)
        .map_err(|e| format!("Mật khẩu trong {} không hợp lệ: {e}.", path.display()))?;
    Ok(Some(credentials))
}

pub fn save_credentials(dir: &Path, credentials: &Credentials) -> Result<(), String> {
    if credentials.username.contains(['\r', '\n']) || credentials.password.contains(['\r', '\n']) {
        return Err("Tên đăng nhập và mật khẩu không được chứa dấu xuống dòng.".to_string());
    }
    let path = dir.join(CREDENTIALS_FILE);
    write_atomic(&path, encode_credentials(credentials).as_bytes(), true)
        .map_err(|e| io_error("Không lưu được tài khoản tại", &path, e))
}

// ── Thư mục chia sẻ gần nhất ─────────────────────────────────────────────────

/// Tải thư mục đã lưu từ lần trước, nếu có VÀ vẫn còn tồn tại trên đĩa. Trả `None` nếu chưa từng
/// lưu, hoặc thư mục đó đã bị xoá/đổi tên/ổ đĩa rời đã tháo — để nơi gọi rơi về mặc định.
pub fn load_last_folder(dir: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(dir.join(LAST_FOLDER_FILE)).ok()?;
    let path = PathBuf::from(text.trim_end_matches(['\r', '\n']));
    path.is_dir().then_some(path)
}

pub fn save_last_folder(dir: &Path, folder: &Path) -> Result<(), String> {
    let path = dir.join(LAST_FOLDER_FILE);
    write_atomic(&path, folder.to_string_lossy().as_bytes(), false)
        .map_err(|e| io_error("Không lưu được thư mục chia sẻ tại", &path, e))
}

// ── Cổng ─────────────────────────────────────────────────────────────────────

/// Tải cổng đã lưu; `None` nếu chưa có hoặc không hợp lệ (ngoài dải 1024–65535).
pub fn load_port(dir: &Path) -> Option<u16> {
    let text = std::fs::read_to_string(dir.join(PORT_FILE)).ok()?;
    parse_port(&text).ok()
}

pub fn save_port(dir: &Path, port: u16) -> Result<(), String> {
    let path = dir.join(PORT_FILE);
    write_atomic(&path, port.to_string().as_bytes(), false)
        .map_err(|e| io_error("Không lưu được cổng tại", &path, e))
}

// ── Host key ─────────────────────────────────────────────────────────────────

/// Tải các host key đã lưu, hoặc sinh mới nếu chưa có. Sinh CẢ Ed25519 (hiện đại, nhanh) LẪN RSA
/// (để tương thích các thư viện SFTP cũ trên một số app di động chỉ hỗ trợ RSA) — russh sẽ tự
/// thương lượng với client để chọn loại khoá mà client hỗ trợ.
///
/// RSA dùng 2048-bit thay vì mặc định 4096-bit của thư viện: khoá này CHỈ dùng làm phương án dự
/// phòng cho client cũ — 2048-bit vẫn là tiêu chuẩn RSA phổ biến và AN TOÀN cho một công cụ chia
/// sẻ file trong mạng LAN, trong khi nhanh hơn 4096-bit RẤT NHIỀU lần để sinh (vài giây thay vì
/// có thể hơn một phút ở máy yếu).
pub fn load_or_create_host_keys(dir: &Path) -> Result<Vec<PrivateKey>, String> {
    let mut keys = Vec::new();

    let ed25519_path = dir.join(HOST_KEY_ED25519_FILE);
    let ed25519_key = if ed25519_path.exists() {
        PrivateKey::read_openssh_file(&ed25519_path).map_err(|e| {
            format!(
                "Không đọc được host key tại {}: {e}",
                ed25519_path.display()
            )
        })?
    } else {
        let key = PrivateKey::random(&mut rand::thread_rng(), Algorithm::Ed25519)
            .map_err(|e| format!("Không tạo được host key: {e}"))?;
        key.write_openssh_file(&ed25519_path, LineEnding::LF)
            .map_err(|e| {
                format!(
                    "Không lưu được host key tại {}: {e}",
                    ed25519_path.display()
                )
            })?;
        key
    };
    keys.push(ed25519_key);

    let rsa_path = dir.join(HOST_KEY_RSA_FILE);
    let rsa_key = if rsa_path.exists() {
        PrivateKey::read_openssh_file(&rsa_path)
            .map_err(|e| format!("Không đọc được host key tại {}: {e}", rsa_path.display()))?
    } else {
        let keypair =
            russh::keys::ssh_key::private::RsaKeypair::random(&mut rand::thread_rng(), 2048)
                .map_err(|e| format!("Không tạo được RSA host key: {e}"))?;
        let key = PrivateKey::from(keypair);
        key.write_openssh_file(&rsa_path, LineEnding::LF)
            .map_err(|e| format!("Không lưu được host key tại {}: {e}", rsa_path.display()))?;
        key
    };
    keys.push(rsa_key);

    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Thư mục tạm riêng cho từng test, tự dọn khi test kết thúc.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "peashare-storage-test-{}-{name}",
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

    fn creds(user: &str, pass: &str) -> Credentials {
        Credentials {
            username: user.to_string(),
            password: pass.to_string(),
        }
    }

    #[test]
    fn credentials_round_trip() {
        let tmp = TempDir::new("cred-roundtrip");
        assert_eq!(load_credentials(&tmp.0), Ok(None), "chưa có file");

        let saved = creds("user_01", "mat khau co dau cach");
        save_credentials(&tmp.0, &saved).unwrap();
        assert_eq!(load_credentials(&tmp.0), Ok(Some(saved)));
    }

    #[test]
    fn password_with_edge_spaces_is_preserved() {
        let tmp = TempDir::new("cred-spaces");
        let saved = creds("alice", "  khoang trang  ");
        save_credentials(&tmp.0, &saved).unwrap();
        let loaded = load_credentials(&tmp.0).unwrap().unwrap();
        assert_eq!(
            loaded.password, "  khoang trang  ",
            "không được trim mật khẩu"
        );
    }

    #[test]
    fn reads_the_egui_era_format_and_crlf() {
        let tmp = TempDir::new("cred-egui");
        std::fs::write(tmp.0.join(CREDENTIALS_FILE), "share\nabcd2345ef\n").unwrap();
        assert_eq!(
            load_credentials(&tmp.0),
            Ok(Some(creds("share", "abcd2345ef")))
        );

        std::fs::write(tmp.0.join(CREDENTIALS_FILE), "share\r\nabcd2345ef\r\n").unwrap();
        assert_eq!(
            load_credentials(&tmp.0),
            Ok(Some(creds("share", "abcd2345ef")))
        );
    }

    #[test]
    fn invalid_credentials_file_is_reported() {
        let tmp = TempDir::new("cred-invalid");
        std::fs::write(tmp.0.join(CREDENTIALS_FILE), "chi-mot-dong").unwrap();
        assert!(load_credentials(&tmp.0).is_err(), "thiếu dòng mật khẩu");

        std::fs::write(tmp.0.join(CREDENTIALS_FILE), "user\nabc\n").unwrap();
        assert!(
            load_credentials(&tmp.0).is_err(),
            "mật khẩu quá ngắn theo quy tắc của UI"
        );

        std::fs::write(tmp.0.join(CREDENTIALS_FILE), "\nmatkhau-ok\n").unwrap();
        assert!(load_credentials(&tmp.0).is_err(), "tên đăng nhập rỗng");
    }

    #[test]
    fn newlines_in_credentials_are_rejected_on_save() {
        let tmp = TempDir::new("cred-newline");
        assert!(save_credentials(&tmp.0, &creds("user", "abc\ndef123")).is_err());
        assert!(!tmp.0.join(CREDENTIALS_FILE).exists());
    }

    #[test]
    fn saving_leaves_no_temp_file_behind() {
        let tmp = TempDir::new("no-tmp");
        save_credentials(&tmp.0, &creds("user", "matkhau1")).unwrap();
        save_credentials(&tmp.0, &creds("user", "matkhau2")).unwrap();
        save_port(&tmp.0, 2222).unwrap();
        let leftovers: Vec<_> = std::fs::read_dir(&tmp.0)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "tmp"))
            .collect();
        assert!(leftovers.is_empty(), "còn file tạm: {leftovers:?}");
    }

    #[cfg(unix)]
    #[test]
    fn credentials_file_is_private_on_unix() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new("cred-perm");
        save_credentials(&tmp.0, &creds("user", "matkhau1")).unwrap();
        let mode = std::fs::metadata(tmp.0.join(CREDENTIALS_FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn last_folder_round_trip_and_missing_folder() {
        let tmp = TempDir::new("folder");
        assert_eq!(load_last_folder(&tmp.0), None, "chưa có file");

        let shared = tmp.0.join("chia se");
        std::fs::create_dir_all(&shared).unwrap();
        save_last_folder(&tmp.0, &shared).unwrap();
        assert_eq!(load_last_folder(&tmp.0), Some(shared.clone()));

        std::fs::remove_dir_all(&shared).unwrap();
        assert_eq!(
            load_last_folder(&tmp.0),
            None,
            "thư mục đã bị xoá → rơi về mặc định"
        );
    }

    #[test]
    fn port_round_trip_and_validation() {
        let tmp = TempDir::new("port");
        assert_eq!(load_port(&tmp.0), None);

        save_port(&tmp.0, 8022).unwrap();
        assert_eq!(load_port(&tmp.0), Some(8022));

        std::fs::write(tmp.0.join(PORT_FILE), "80").unwrap();
        assert_eq!(load_port(&tmp.0), None, "ngoài dải cho phép");
        std::fs::write(tmp.0.join(PORT_FILE), "abc").unwrap();
        assert_eq!(load_port(&tmp.0), None);
    }

    #[test]
    fn host_keys_are_created_once_and_reused() {
        let tmp = TempDir::new("hostkeys");
        let first = load_or_create_host_keys(&tmp.0).unwrap();
        assert_eq!(first.len(), 2);
        assert!(tmp.0.join(HOST_KEY_ED25519_FILE).exists());
        assert!(tmp.0.join(HOST_KEY_RSA_FILE).exists());

        // Lần sau phải ĐỌC LẠI đúng khoá cũ (client không bị cảnh báo "host key đổi").
        let second = load_or_create_host_keys(&tmp.0).unwrap();
        assert_eq!(first[0].public_key(), second[0].public_key());
        assert_eq!(first[1].public_key(), second[1].public_key());
    }
}
