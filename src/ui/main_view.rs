//! Cửa sổ chính: khung nền, bố cục các khối và lớp thông báo.
//!
//! Hiện mới có khối Server; các khối Tài khoản, Thư mục chia sẻ và Kết nối sẽ được thêm vào
//! đây ở Phần 3, còn bố cục cuối cùng được chỉnh ở Phần 4.

use gpui_kit::{
    div, px, AppContext as _, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
};

use crate::store::Store;
use crate::ui::components::toast_host;
use crate::ui::sections::ServerSection;
use crate::ui::theme;

pub struct MainView {
    store: Entity<Store>,
    server: Entity<ServerSection>,
}

impl MainView {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Vẽ lại lớp thông báo mỗi khi Store đổi.
        cx.observe(&store, |_this, _store, cx| cx.notify()).detach();

        let server = cx.new(|cx| ServerSection::new(store.clone(), window, cx));
        Self { store, server }
    }
}

impl Render for MainView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(cx);
        let toasts = self.store.read(cx).state().toasts.clone();

        div()
            .relative()
            .size_full()
            .bg(p.canvas)
            .text_color(p.ink)
            .text_size(px(theme::BODY))
            .child(
                div().size_full().flex().justify_center().child(
                    div()
                        .w_full()
                        .max_w(px(640.))
                        .p_10()
                        .child(self.server.clone()),
                ),
            )
            .child(toast_host(toasts.as_slice(), &self.store, &p))
    }
}
