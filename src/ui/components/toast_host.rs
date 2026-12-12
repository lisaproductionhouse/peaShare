//! Lớp thông báo nổi ở đáy cửa sổ, vẽ từ `state.toasts`. Bấm vào một thông báo để đóng ngay.

use gpui_kit::component::{Icon, IconName, Sizable as _};
use gpui_kit::{
    div, px, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled,
};

use crate::model::{Action, Toast, ToastKind};
use crate::store::{Store, StoreExt};
use crate::ui::theme::{self, Palette};

/// Cột thông báo căn giữa, neo ở đáy. Khi không có thông báo nào, phần tử này không chiếm chỗ
/// và không chặn chuột của nội dung bên dưới.
pub fn toast_host(toasts: &[Toast], store: &Entity<Store>, p: &Palette) -> impl IntoElement {
    div()
        .absolute()
        .bottom_6()
        .left_0()
        .right_0()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .children(toasts.iter().map(|toast| toast_row(toast, store, p)))
}

fn toast_row(toast: &Toast, store: &Entity<Store>, p: &Palette) -> impl IntoElement {
    let (icon, color) = match toast.kind {
        ToastKind::Success => (IconName::CircleCheck, p.pea_strong),
        ToastKind::Info => (IconName::Info, p.info),
        ToastKind::Warning => (IconName::TriangleAlert, p.warning),
        ToastKind::Error => (IconName::CircleX, p.danger),
    };
    let id = toast.id;
    let store = store.clone();

    div()
        .id(SharedString::from(format!("toast-{}", id.0)))
        .flex()
        .items_center()
        .gap_2()
        .px_4()
        .py_2()
        .max_w(px(560.))
        .rounded_lg()
        .border_1()
        .border_color(p.line_strong)
        .bg(p.surface)
        .shadow_md()
        .text_size(px(theme::SMALL))
        .text_color(p.ink)
        .cursor_pointer()
        .on_click(move |_, _, cx| store.dispatch(Action::DismissToast(id), cx))
        .child(Icon::new(icon).small().text_color(color))
        .child(toast.message.clone())
}
