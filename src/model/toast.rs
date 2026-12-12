//! Thông báo ngắn (toast): xác nhận một thao tác hoặc báo lỗi.
//!
//! Toast là dữ liệu thuần nằm trong `AppState`; view chỉ việc vẽ `state.toasts`. Việc tự đóng
//! sau một khoảng thời gian được mô tả bằng `Effect::Delay`.

use std::time::Duration;

use super::action::Action;
use super::effect::{Effect, Effects};
use super::state::AppState;

/// Số toast tối đa hiện cùng lúc; cái cũ nhất bị đẩy ra khi vượt.
pub const MAX_TOASTS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ToastId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Info,
    Warning,
    Error,
}

impl ToastKind {
    /// Thời gian hiển thị trước khi tự đóng; lỗi ở lâu hơn để kịp đọc.
    pub fn lifetime(self) -> Duration {
        match self {
            ToastKind::Success | ToastKind::Info => Duration::from_millis(2200),
            ToastKind::Warning => Duration::from_millis(3500),
            ToastKind::Error => Duration::from_millis(5000),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub id: ToastId,
    pub kind: ToastKind,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub struct Toasts {
    items: Vec<Toast>,
    next_id: u64,
}

impl Toasts {
    pub fn push(&mut self, kind: ToastKind, message: String) -> ToastId {
        self.next_id += 1;
        let id = ToastId(self.next_id);
        self.items.push(Toast { id, kind, message });
        while self.items.len() > MAX_TOASTS {
            self.items.remove(0);
        }
        id
    }

    /// Đóng một toast. Id không còn tồn tại (đã bị đẩy ra hoặc đã đóng) thì bỏ qua.
    pub fn dismiss(&mut self, id: ToastId) {
        self.items.retain(|toast| toast.id != id);
    }

    /// Từ cũ đến mới.
    pub fn as_slice(&self) -> &[Toast] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

impl AppState {
    /// Thêm một toast và hẹn giờ tự đóng.
    pub(super) fn notify(&mut self, fx: &mut Effects, kind: ToastKind, message: impl Into<String>) {
        let id = self.toasts.push(kind, message.into());
        fx.push(Effect::Delay {
            after: kind.lifetime(),
            action: Action::DismissToast(id),
        });
    }
}
