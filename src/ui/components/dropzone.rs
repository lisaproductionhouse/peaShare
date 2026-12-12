//! Lớp phủ toàn cửa sổ hiện ra khi người dùng kéo thư mục từ bên ngoài vào.
//!
//! Lớp phủ nằm trên cùng, trong suốt và không chặn chuột. Chỉ khi có thứ đang được kéo lướt qua
//! (`drag_over`) nó mới hiện rõ. Việc nhận thả do phần tử gốc của cửa sổ đảm nhiệm (`on_drop`).

use gpui_kit::component::{Icon, IconName, Sizable as _};
use gpui_kit::{
    div, px, ExternalPaths, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled,
};

use super::text::hint;
use crate::ui::theme::{self, Palette};

/// Đặt làm phần tử con CUỐI của một phần tử cha có `.relative()` bao trọn cửa sổ.
pub fn drop_overlay(p: &Palette) -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(p.canvas.opacity(0.9))
        .opacity(0.0)
        .drag_over::<ExternalPaths>(|style, _paths, _window, _cx| style.opacity(1.0))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .px_10()
                .py_8()
                .rounded(px(20.))
                .border_2()
                .border_dashed()
                .border_color(p.pea_strong)
                .bg(p.pea_wash)
                .child(
                    Icon::new(IconName::FolderOpen)
                        .large()
                        .text_color(p.pea_strong),
                )
                .child(
                    div()
                        .text_size(px(theme::TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.pea_strong)
                        .child("Thả thư mục để chia sẻ"),
                )
                .child(hint("Mỗi lần chỉ chia sẻ được một thư mục.", p)),
        )
}
