//! Khối 3 — Thư mục chia sẻ.
//!
//! Một vùng nét đứt vừa hiển thị thư mục đang chia sẻ vừa là nơi thả thư mục từ Explorer: khi có
//! thư mục được kéo lướt qua, viền và nền của vùng này đổi sang màu xanh. Cả cửa sổ cũng nhận
//! thả (xem `MainView`); vùng này chỉ cho người dùng thấy nơi nào "thả được".

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    div, px, Context, Entity, ExternalPaths, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Window,
};

use crate::model::Action;
use crate::store::{Store, StoreExt};
use crate::ui::components::{hint, mono, section_title};
use crate::ui::format::middle_ellipsis;
use crate::ui::theme;

pub struct ShareSection {
    store: Entity<Store>,
}

impl ShareSection {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |_this, _store, cx| cx.notify()).detach();
        Self { store }
    }
}

impl Render for ShareSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.store.read(cx).state().clone();
        let share = &state.share;
        let p = theme::palette(cx);

        // ── Tiêu đề và nút mở hộp thoại chọn thư mục
        let pick = {
            let store = self.store.clone();
            Button::new("pick-folder")
                .outline()
                .small()
                .label("Chọn thư mục…")
                .disabled(share.dialog_open)
                .on_click(move |_, _, cx| store.dispatch(Action::PickFolder, cx))
        };
        // Hàng tiêu đề chỉ gồm tên nhóm và nút nên luôn vừa bề ngang tấm nền; dòng giải thích
        // (dài hơn) đặt riêng bên dưới.
        let header = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(section_title("Thư mục chia sẻ", &p))
                    .child(pick),
            )
            .child(hint("Thiết bị khác sẽ thấy nội dung của thư mục này.", &p));

        // ── Vùng thả: hiện thư mục hiện tại, đổi màu khi có thư mục được kéo lướt qua
        let accent = p.pea_strong;
        let wash = p.pea_wash;
        let zone = div()
            .flex()
            .items_center()
            .gap_4()
            .p_4()
            .rounded(px(12.))
            .border_1()
            .border_dashed()
            .border_color(p.line_strong)
            .bg(p.canvas)
            .drag_over::<ExternalPaths>(move |style, _paths, _window, _cx| {
                style.border_color(accent).bg(wash)
            })
            .child(
                Icon::new(IconName::FolderOpen)
                    .large()
                    .text_color(p.pea_strong),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(theme::BODY))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.ink)
                            .truncate()
                            .child(share.folder_name()),
                    )
                    .child(mono(
                        middle_ellipsis(&share.display_path(), 38),
                        12.0,
                        p.ink_soft,
                    ))
                    .child(hint("Kéo thả thư mục khác vào đây để đổi.", &p)),
            );

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(header)
            .child(zone)
    }
}
