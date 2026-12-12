//! Khối 2 — Tài khoản đăng nhập.
//!
//! Hai lớp dữ liệu: `saved` (đang áp dụng cho kết nối mới) và các `*_input` (bản nháp trong ô
//! nhập). Chỉ nút "Lưu tài khoản" mới chép bản nháp sang `saved`.

use std::fmt;

use super::bridge::BackendCommand;
use super::effect::{Effect, Effects};
use super::state::AppState;
use super::toast::ToastKind;
use super::Rev;

pub const DEFAULT_USERNAME: &str = "user";
pub const DEFAULT_PASSWORD: &str = "88888888";
pub const USERNAME_MAX_LEN: usize = 32;
pub const PASSWORD_MIN_LEN: usize = 6;
pub const PASSWORD_MAX_LEN: usize = 64;
/// Độ dài mật khẩu do nút "tạo ngẫu nhiên" sinh ra (~70 bit entropy).
pub const GENERATED_PASSWORD_LEN: usize = 12;

#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    pub username: String,
    pub password: String,
}

/// `Debug` che mật khẩu để không lọt vào log hay thông báo panic.
impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credentials")
            .field("username", &self.username)
            .field("password", &"********")
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsernameError {
    Empty,
    TooLong,
    InvalidChar,
}

impl fmt::Display for UsernameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UsernameError::Empty => f.write_str("Tên đăng nhập không được để trống"),
            UsernameError::TooLong => {
                write!(f, "Tên đăng nhập tối đa {USERNAME_MAX_LEN} ký tự")
            }
            UsernameError::InvalidChar => {
                f.write_str("Tên đăng nhập chỉ dùng chữ cái, chữ số và các ký tự _ - .")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordError {
    Empty,
    TooShort,
    TooLong,
}

impl fmt::Display for PasswordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PasswordError::Empty => f.write_str("Mật khẩu không được để trống"),
            PasswordError::TooShort => {
                write!(f, "Mật khẩu tối thiểu {PASSWORD_MIN_LEN} ký tự")
            }
            PasswordError::TooLong => write!(f, "Mật khẩu tối đa {PASSWORD_MAX_LEN} ký tự"),
        }
    }
}

pub fn validate_username(value: &str) -> Result<(), UsernameError> {
    if value.is_empty() {
        return Err(UsernameError::Empty);
    }
    if value.chars().count() > USERNAME_MAX_LEN {
        return Err(UsernameError::TooLong);
    }
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    if !value.chars().all(allowed) {
        return Err(UsernameError::InvalidChar);
    }
    Ok(())
}

pub fn validate_password(value: &str) -> Result<(), PasswordError> {
    let len = value.chars().count();
    if len == 0 {
        Err(PasswordError::Empty)
    } else if len < PASSWORD_MIN_LEN {
        Err(PasswordError::TooShort)
    } else if len > PASSWORD_MAX_LEN {
        Err(PasswordError::TooLong)
    } else {
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct AccountState {
    /// Tài khoản đang áp dụng cho các kết nối mới.
    pub saved: Credentials,
    /// Bản nháp trong ô "Tên đăng nhập".
    pub username_input: String,
    /// Bản nháp trong ô "Mật khẩu".
    pub password_input: String,
    pub password_visible: bool,
    /// Tăng khi *code* ghi đè `username_input`; xem [`Rev`].
    pub username_rev: Rev,
    /// Tăng khi *code* ghi đè `password_input` (ví dụ tạo mật khẩu ngẫu nhiên).
    pub password_rev: Rev,
}

impl AccountState {
    pub fn new(saved: Credentials) -> Self {
        Self {
            username_input: saved.username.clone(),
            password_input: saved.password.clone(),
            saved,
            password_visible: false,
            username_rev: Rev::default(),
            password_rev: Rev::default(),
        }
    }

    pub fn username_error(&self) -> Option<UsernameError> {
        validate_username(&self.username_input).err()
    }

    pub fn password_error(&self) -> Option<PasswordError> {
        validate_password(&self.password_input).err()
    }

    pub fn is_username_dirty(&self) -> bool {
        self.username_input != self.saved.username
    }

    pub fn is_password_dirty(&self) -> bool {
        self.password_input != self.saved.password
    }

    /// Có thay đổi chưa lưu.
    pub fn is_dirty(&self) -> bool {
        self.is_username_dirty() || self.is_password_dirty()
    }

    /// Nút "Lưu tài khoản" chỉ nên bật khi có thay đổi và cả hai ô đều hợp lệ.
    pub fn can_save(&self) -> bool {
        self.is_dirty() && self.username_error().is_none() && self.password_error().is_none()
    }

    /// Mật khẩu để hiển thị: nguyên văn khi đang "hiện", ngược lại là dãy dấu chấm.
    pub fn display_password(&self) -> String {
        if self.password_visible {
            self.password_input.clone()
        } else {
            "•".repeat(self.password_input.chars().count())
        }
    }
}

impl AppState {
    pub(super) fn on_edit_username(&mut self, text: String) {
        self.account.username_input = text;
    }

    pub(super) fn on_edit_password(&mut self, text: String) {
        self.account.password_input = text;
    }

    pub(super) fn on_toggle_password_visibility(&mut self) {
        self.account.password_visible = !self.account.password_visible;
    }

    pub(super) fn on_generate_password(&mut self, fx: &mut Effects) {
        // Sinh số ngẫu nhiên là việc "bên ngoài" (cần nguồn entropy của hệ điều hành) nên đi
        // qua Effect; kết quả quay lại bằng Action::PasswordGenerated.
        fx.push(Effect::GeneratePassword {
            length: GENERATED_PASSWORD_LEN,
        });
    }

    pub(super) fn on_password_generated(&mut self, password: String, fx: &mut Effects) {
        self.account.password_input = password;
        // Hiện luôn để người dùng thấy mật khẩu vừa tạo.
        self.account.password_visible = true;
        self.account.password_rev.bump();
        self.notify(
            fx,
            ToastKind::Info,
            "Đã tạo mật khẩu mới. Bấm “Lưu tài khoản” để áp dụng",
        );
    }

    pub(super) fn on_save_account(&mut self, fx: &mut Effects) {
        if let Some(error) = self.account.username_error() {
            self.notify(fx, ToastKind::Error, format!("Chưa lưu được: {error}"));
            return;
        }
        if let Some(error) = self.account.password_error() {
            self.notify(fx, ToastKind::Error, format!("Chưa lưu được: {error}"));
            return;
        }
        if !self.account.is_dirty() {
            self.notify(fx, ToastKind::Info, "Tài khoản chưa có thay đổi nào để lưu");
            return;
        }

        let credentials = Credentials {
            username: self.account.username_input.clone(),
            password: self.account.password_input.clone(),
        };
        self.account.saved = credentials.clone();
        // BACKEND-HOOK(update-credentials): báo cho lõi SFTP tài khoản mới. Chỉ áp dụng cho
        // các kết nối mở sau thời điểm này; phiên đang chạy giữ nguyên.
        fx.push(Effect::Backend(BackendCommand::UpdateCredentials(credentials)));
        self.notify(
            fx,
            ToastKind::Success,
            "Đã lưu tài khoản. Áp dụng cho các kết nối mới",
        );
    }

    pub(super) fn on_copy_username(&mut self, fx: &mut Effects) {
        let text = self.account.username_input.clone();
        if text.is_empty() {
            self.notify(fx, ToastKind::Warning, "Tên đăng nhập đang trống");
            return;
        }
        fx.push(Effect::CopyToClipboard(text));
        if self.account.is_username_dirty() {
            self.notify(
                fx,
                ToastKind::Warning,
                "Đã sao chép tên đăng nhập, nhưng thay đổi chưa được lưu",
            );
        } else {
            self.notify(fx, ToastKind::Success, "Đã sao chép tên đăng nhập");
        }
    }

    pub(super) fn on_copy_password(&mut self, fx: &mut Effects) {
        let text = self.account.password_input.clone();
        if text.is_empty() {
            self.notify(fx, ToastKind::Warning, "Mật khẩu đang trống");
            return;
        }
        fx.push(Effect::CopyToClipboard(text));
        if self.account.is_password_dirty() {
            self.notify(
                fx,
                ToastKind::Warning,
                "Đã sao chép mật khẩu, nhưng thay đổi chưa được lưu",
            );
        } else {
            self.notify(fx, ToastKind::Success, "Đã sao chép mật khẩu");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn username_rules() {
        assert_eq!(validate_username("user"), Ok(()));
        assert_eq!(validate_username("a.b_c-9"), Ok(()));
        assert_eq!(validate_username(""), Err(UsernameError::Empty));
        assert_eq!(validate_username(&"a".repeat(33)), Err(UsernameError::TooLong));
        assert_eq!(validate_username(&"a".repeat(32)), Ok(()));
        assert_eq!(validate_username("a b"), Err(UsernameError::InvalidChar));
        assert_eq!(validate_username("tên"), Err(UsernameError::InvalidChar));
    }

    #[test]
    fn password_rules() {
        assert_eq!(validate_password("88888888"), Ok(()));
        assert_eq!(validate_password(""), Err(PasswordError::Empty));
        assert_eq!(validate_password("12345"), Err(PasswordError::TooShort));
        assert_eq!(validate_password("123456"), Ok(()));
        assert_eq!(validate_password(&"x".repeat(65)), Err(PasswordError::TooLong));
    }

    #[test]
    fn credentials_debug_hides_password() {
        let credentials = Credentials {
            username: "user".into(),
            password: "super-secret".into(),
        };
        let printed = format!("{credentials:?}");
        assert!(printed.contains("user"));
        assert!(!printed.contains("super-secret"));
    }

    #[test]
    fn display_password_masks_unless_visible() {
        let mut account = AccountState::new(Credentials {
            username: "user".into(),
            password: "88888888".into(),
        });
        assert_eq!(account.display_password(), "••••••••");
        account.password_visible = true;
        assert_eq!(account.display_password(), "88888888");
    }
}
