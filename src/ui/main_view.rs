//! Cửa sổ chính: nền, đầu trang, bố cục hai cột, lớp kéo-thả và lớp thông báo.
//!
//! ```text
//! ┌────────────────────────────────────────────────────────────────┐
//! │ ▭● peaShare                                                    │
//! │                                                                │
//! │  [vỏ đậu] Đang chạy                    ┌── tấm thiết lập ────┐ │
//! │  Địa chỉ kết nối  sftp://…  ⧉          │ Tài khoản đăng nhập │ │
//! │  Cổng             − 2222 +             │ ─────────────────── │ │
//! │                                        │ Thư mục chia sẻ     │ │
//! │  Thiết bị đang kết nối            2    └─────────────────────┘ │
//! │  Nhật ký kết nối                                               │
//! └────────────────────────────────────────────────────────────────┘
//! ```
//!
//! Cột trái là "đang xảy ra gì" (trạng thái, thiết bị), cột phải là "thiết lập". Cột trái thoáng
//! trên nền, cột phải gom vào một tấm nền duy nhất để mắt biết đâu là chỗ chỉnh sửa.

use gpui_kit::{
    div, px, AppContext as _, Context, Entity, ExternalPaths, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window,
};

use crate::model::{Action, DroppedPath};
use crate::store::{Store, StoreExt};
use crate::ui::components::{divider, drop_overlay, sheet, toast_host};
use crate::ui::sections::{AccountSection, ConnectionsSection, ServerSection, ShareSection};
use crate::ui::theme::{self, Palette};

pub struct MainView {
    store: Entity<Store>,
    server: Entity<ServerSection>,
    connections: Entity<ConnectionsSection>,
    account: Entity<AccountSection>,
    share: Entity<ShareSection>,
    /// Theo dõi chế độ sáng/tối của hệ điều hành; giữ lại để đăng ký không bị huỷ.
    _appearance: Subscription,
}

impl MainView {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Vẽ lại lớp thông báo mỗi khi Store đổi.
        cx.observe(&store, |_this, _store, cx| cx.notify()).detach();

        // Đối chiếu theme với chế độ sáng/tối của chính cửa sổ, rồi theo dõi thay đổi.
        let appearance = theme::follow_system(window, cx);

        let server = cx.new(|cx| ServerSection::new(store.clone(), window, cx));
        let connections = cx.new(|cx| ConnectionsSection::new(store.clone(), cx));
        let account = cx.new(|cx| AccountSection::new(store.clone(), window, cx));
        let share = cx.new(|cx| ShareSection::new(store.clone(), cx));

        Self {
            store,
            server,
            connections,
            account,
            share,
            _appearance: appearance,
        }
    }
}

impl Render for MainView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(cx);
        let toasts = self.store.read(cx).state().toasts.clone();
        let store = self.store.clone();

        // Cột trái: trạng thái server rồi đến danh sách thiết bị và nhật ký.
        let left = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .gap_8()
            .child(self.server.clone())
            .child(self.connections.clone());

        // Cột phải: một tấm nền duy nhất chứa các thiết lập.
        let right = div().flex_shrink_0().w(px(380.)).child(
            sheet(&p)
                .child(self.account.clone())
                .child(divider(&p))
                .child(self.share.clone()),
        );

        let page = div()
            .w_full()
            .max_w(px(1000.))
            .flex()
            .flex_col()
            .px_10()
            .pb_6()
            .gap_2()
            .child(header(&p))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_10()
                    .child(left)
                    .child(right),
            );

        div()
            .id("app-root")
            .relative()
            .size_full()
            .bg(p.canvas)
            .text_color(p.ink)
            .text_size(px(theme::BODY))
            // Thả thư mục vào bất kỳ đâu trong cửa sổ.
            .on_drop(move |paths: &ExternalPaths, _window, cx| {
                let items: Vec<DroppedPath> = paths
                    .paths()
                    .iter()
                    .cloned()
                    .map(DroppedPath::probe)
                    .collect();
                store.dispatch(Action::PathsDropped(items), cx);
            })
            .child(
                div()
                    .id("app-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .child(div().w_full().flex().justify_center().child(page)),
            )
            .child(drop_overlay(&p))
            .child(toast_host(toasts.as_slice(), &self.store, &p))
    }
}

/// Đầu trang: dấu hiệu nhận diện và tên ứng dụng.
fn header(p: &Palette) -> impl IntoElement {
    div().flex().items_center().h(px(56.)).child(brand(p))
}

/// Dấu hiệu nhận diện: ba hạt đậu trong một vỏ đậu (khác với công tắc, chỉ có một hạt), cạnh
/// tên ứng dụng. Cùng ngôn ngữ hình ảnh với biểu tượng của file `.exe`.
fn brand(p: &Palette) -> impl IntoElement {
    let pea = || div().flex_shrink_0().size(px(8.)).rounded_full().bg(p.pea_on);
    div()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_between()
                .w(px(40.))
                .h(px(20.))
                .px(px(4.))
                .rounded_full()
                .border_1()
                .border_color(p.pod_on_line)
                .bg(p.pod_on)
                .child(pea())
                .child(pea())
                .child(pea()),
        )
        .child(
            div()
                .text_size(px(theme::TITLE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child("peaShare"),
        )
}
