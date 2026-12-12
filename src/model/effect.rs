//! Việc cần làm "bên ngoài" mà `AppState::reduce` yêu cầu.
//!
//! Reducer là hàm thuần nên không tự chép clipboard, mở hộp thoại hay gọi backend; nó trả về
//! danh sách `Effect` để Store thực thi. Nhờ vậy toàn bộ điểm tiếp xúc với thế giới bên ngoài
//! nằm gọn trong enum này.

use std::time::Duration;

use super::action::Action;
use super::bridge::BackendCommand;

pub type Effects = Vec<Effect>;

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// BACKEND-HOOK(effect-backend): gửi lệnh xuống lõi SFTP.
    Backend(BackendCommand),
    /// Ghi văn bản vào clipboard hệ thống.
    CopyToClipboard(String),
    /// Mở hộp thoại chọn thư mục; kết quả quay lại bằng `Action::FolderPicked`.
    OpenFolderDialog,
    /// Sinh mật khẩu bằng nguồn ngẫu nhiên của hệ điều hành; kết quả quay lại bằng
    /// `Action::PasswordGenerated`.
    GeneratePassword { length: usize },
    /// Gửi lại `action` sau `after` (dùng để tự đóng toast).
    Delay { after: Duration, action: Action },
}
