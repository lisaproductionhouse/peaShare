//! Mọi thứ có thể xảy ra trong ứng dụng, dưới dạng một enum duy nhất.
//!
//! Hai nguồn: (1) người dùng thao tác trên giao diện; (2) kết quả của `Effect` hoặc sự kiện
//! từ backend quay lại. View **chỉ** tạo Action rồi gửi cho Store, không tự sửa state.

use std::path::PathBuf;

use super::bridge::BackendEvent;
use super::share::DroppedPath;
use super::toast::ToastId;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    // ── Khối 1: server và địa chỉ kết nối ───────────────────────────────────────
    /// Nút bật/tắt server.
    ToggleServer,
    /// Bật server nếu đang dừng; không làm gì ở các trạng thái khác (khác `ToggleServer`, không
    /// bao giờ tắt server). `Store::new` gửi Action này một lần ngay sau khi mở app để tự bật.
    StartServer,
    /// Nút sao chép địa chỉ `sftp://ip:cổng`.
    CopyServerUrl,
    /// Người dùng gõ vào ô cổng (nhận nguyên văn, kể cả khi chưa hợp lệ).
    EditPort(String),
    /// Rời ô cổng / nhấn Enter: chuẩn hoá, hoặc hoàn tác nếu đang không hợp lệ.
    CommitPort,
    /// Nút tăng/giảm cổng.
    StepPort(i32),

    // ── Khối 2: tài khoản đăng nhập ─────────────────────────────────────────────
    EditUsername(String),
    EditPassword(String),
    TogglePasswordVisibility,
    /// Nút tạo mật khẩu ngẫu nhiên.
    GeneratePassword,
    SaveAccount,
    CopyUsername,
    CopyPassword,

    // ── Khối 3: thư mục chia sẻ ─────────────────────────────────────────────────
    /// Nút mở hộp thoại chọn thư mục.
    PickFolder,
    /// Thả mục từ Explorer vào cửa sổ. View phân loại tệp/thư mục bằng
    /// `DroppedPath::probe` trước khi gửi.
    PathsDropped(Vec<DroppedPath>),

    // ── Khối 4: kết nối và nhật ký ──────────────────────────────────────────────
    CopyLogPath,

    // ── Hệ thống ────────────────────────────────────────────────────────────────
    DismissToast(ToastId),

    // ── Kết quả quay về (do Store gửi, view không tự tạo) ───────────────────────
    PasswordGenerated(String),
    /// `None` nếu người dùng huỷ hộp thoại.
    FolderPicked(Option<PathBuf>),
    /// BACKEND-HOOK(backend-event): mọi sự kiện từ lõi SFTP đi vào reducer qua đây.
    Backend(BackendEvent),
}
