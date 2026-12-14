//! Các mẩu chữ dùng lại: nhãn trường, gợi ý, báo lỗi, giá trị đơn cách.

use gpui_kit::{div, px, FontWeight, Hsla, IntoElement, ParentElement, SharedString, Styled};

use crate::ui::theme::{self, Palette};

/// Nhãn của một trường, ví dụ "Cổng".
pub fn field_label(text: impl Into<SharedString>, p: &Palette) -> impl IntoElement {
    field_label_colored(text, p.ink_soft)
}

/// Như [`field_label`] nhưng đổi màu được, ví dụ chuyển đỏ khi trường đang không hợp lệ.
pub fn field_label_colored(text: impl Into<SharedString>, color: Hsla) -> impl IntoElement {
    let text: SharedString = text.into();
    div()
        .text_size(px(theme::SMALL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .child(text)
}

/// Dòng gợi ý nhỏ, nhẹ — nói điều người dùng cần biết, không lặp lại nhãn.
pub fn hint(text: impl Into<SharedString>, p: &Palette) -> impl IntoElement {
    let text: SharedString = text.into();
    div()
        .text_size(px(theme::SMALL))
        .text_color(p.ink_faint)
        .child(text)
}

/// Dòng báo lỗi. Nội dung do model cung cấp và đã nói rõ chuyện gì sai, cách sửa thế nào.
pub fn error_text(text: impl Into<SharedString>, p: &Palette) -> impl IntoElement {
    let text: SharedString = text.into();
    div()
        .text_size(px(theme::SMALL))
        .text_color(p.danger)
        .child(text)
}

/// Giá trị người dùng phải đọc hoặc gõ lại chính xác: dùng font đơn cách.
pub fn mono(text: impl Into<SharedString>, size: f32, color: Hsla) -> impl IntoElement {
    let text: SharedString = text.into();
    div()
        .font_family(theme::MONO_FONT)
        .text_size(px(size))
        .text_color(color)
        .child(text)
}

/// Tiêu đề của một nhóm chức năng.
pub fn section_title(text: impl Into<SharedString>, p: &Palette) -> impl IntoElement {
    let text: SharedString = text.into();
    div()
        .text_size(px(theme::TITLE))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.ink)
        .child(text)
}
