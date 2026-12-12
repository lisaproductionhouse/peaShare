//! Nút nhỏ dùng lại. Trả về `Button` để người gọi tự gắn `.on_click(...)`.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{IconName, Sizable as _};

/// Nút chỉ có biểu tượng, nền trong suốt. `label` vừa là tooltip vừa là tên đọc cho trình đọc
/// màn hình, nên phải nói rõ nút làm gì ("Sao chép địa chỉ", không phải "Sao chép").
pub fn icon_button(id: &'static str, icon: IconName, label: &'static str) -> Button {
    Button::new(id)
        .icon(icon)
        .ghost()
        .small()
        .tooltip(label)
        .accessibility_label(label)
}

/// Nút sao chép chuẩn của ứng dụng.
pub fn copy_button(id: &'static str, label: &'static str) -> Button {
    icon_button(id, IconName::Copy, label)
}
