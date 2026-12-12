//! Khung và đường kẻ dùng để gom các nhóm thiết lập.

use gpui_kit::{div, px, Div, IntoElement, Styled};

use crate::ui::theme::Palette;

/// Tấm nền sáng chứa các nhóm thiết lập.
///
/// Trả về `Div` để người gọi tự thêm nội dung: `sheet(&p).child(a).child(divider(&p)).child(b)`.
pub fn sheet(p: &Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .w_full()
        .p_6()
        .rounded(px(16.))
        .border_1()
        .border_color(p.line)
        .bg(p.surface)
}

/// Đường kẻ mảnh ngăn hai nhóm, có khoảng thở phía trên và phía dưới.
pub fn divider(p: &Palette) -> impl IntoElement {
    div().flex_shrink_0().w_full().h(px(1.)).my_6().bg(p.line)
}
