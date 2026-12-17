//! Lớp **Model** — nơi duy nhất chứa dữ liệu hiển thị, sự kiện tương tác và quy tắc cập nhật.
//!
//! Thuần Rust (chỉ dùng `std`), không biết gì về GPUI nên test được rất nhanh:
//! `cargo test --no-default-features`.
//!
//! Luồng dữ liệu một chiều:
//!
//! ```text
//! View ──Action──▶ AppState::reduce ──▶ (state đã cập nhật, Vec<Effect>)
//!  ▲                                              │
//!  └───────── vẽ lại từ AppState ◀────────────────┤
//!                                                 ▼
//!                Store chạy từng Effect (clipboard, hộp thoại, backend, hẹn giờ…)
//!                                                 │
//!                        kết quả quay lại dưới dạng Action
//! ```
//!
//! # Điểm nối backend
//!
//! Mọi chỗ cần sửa khi ghép lõi SFTP thật được đánh dấu bằng comment `BACKEND-HOOK(<tên>)`.
//! Liệt kê toàn bộ: `grep -rn "BACKEND-HOOK" src/`.

pub mod account;
pub mod action;
pub mod bridge;
pub mod connections;
pub mod effect;
pub mod mock;
pub mod password;
pub mod server;
pub mod share;
pub mod state;
pub mod toast;

pub use account::{AccountState, Credentials, PasswordError, UsernameError};
pub use action::Action;
pub use bridge::{Backend, BackendCommand, BackendEvent, EventSink, ServerConfig};
pub use connections::{
    ConnectedDevice, ConnectionsState, CurrentFile, DeviceActivity, DeviceId, DeviceKind,
    DeviceLive, TransferDirection, TransferInfo,
};
pub use effect::{Effect, Effects};
pub use server::{PortError, ServerState, ServerStatus};
pub use share::{DroppedPath, ShareState};
pub use state::AppState;
pub use toast::{Toast, ToastId, ToastKind, Toasts};

/// Bộ đếm "ghi đè từ code" cho một ô nhập.
///
/// GPUI không có ô nhập kiểu "controlled": text nằm trong widget. Khi người dùng gõ, widget
/// phát sự kiện và UI gửi `Action::Edit…` → state luôn khớp widget, **không** tăng `Rev`.
/// Khi chính code đổi giá trị (tạo mật khẩu, hoàn tác cổng sai…), state tăng `Rev`; view so
/// sánh với `Rev` đã đồng bộ lần trước và, nếu khác, đẩy lại text vào widget.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rev(pub u32);

impl Rev {
    pub fn bump(&mut self) {
        self.0 = self.0.wrapping_add(1);
    }
}
