//! Khối 4 — Thiết bị đang kết nối và nhật ký kết nối.
//!
//! Mỗi thiết bị là một "hạt đậu" (chấm xanh) kèm tên, loại máy, địa chỉ IP và thời gian đã kết
//! nối. Khi chưa có thiết bị nào, hiện một vỏ đậu rỗng nét đứt cùng lời hướng dẫn tuỳ theo trạng
//! thái server. Phía dưới là đường dẫn file nhật ký với nút sao chép.

use std::time::Duration;

use gpui_kit::{
    div, px, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Task, Window,
};

use crate::model::{Action, ConnectedDevice, ServerStatus};
use crate::store::{Store, StoreExt};
use crate::ui::components::{copy_button, field_label, hint, mono, section_title};
use crate::ui::format::{elapsed_vi, middle_ellipsis};
use crate::ui::theme::{self, Palette};

/// Chu kỳ vẽ lại để nhãn "vừa xong", "3 phút trước" luôn đúng.
const REFRESH_EVERY: Duration = Duration::from_secs(15);

pub struct ConnectionsSection {
    store: Entity<Store>,
    /// Tác vụ vẽ lại định kỳ; bị huỷ tự động khi view bị gỡ.
    _ticker: Task<()>,
}

impl ConnectionsSection {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |_this, _store, cx| cx.notify()).detach();

        let ticker = cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(REFRESH_EVERY).await;
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        });

        Self {
            store,
            _ticker: ticker,
        }
    }
}

impl Render for ConnectionsSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.store.read(cx).state().clone();
        let p = theme::palette(cx);
        let connections = &state.connections;
        let count = connections.count();

        // ── Tiêu đề kèm huy hiệu số lượng
        let (badge_fill, badge_text) = if count > 0 {
            (p.pea_wash, p.pea_strong)
        } else {
            (p.line, p.ink_soft)
        };
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .child(section_title("Thiết bị đang kết nối", &p))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(22.))
                    .min_w(px(22.))
                    .px_2()
                    .rounded_full()
                    .bg(badge_fill)
                    .text_color(badge_text)
                    .text_size(px(theme::CAPTION))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(count.to_string()),
            );

        // ── Danh sách hoặc trạng thái trống
        let body = if connections.is_empty() {
            empty_state(state.server.status, &p).into_any_element()
        } else {
            device_list(&connections.devices, &p).into_any_element()
        };

        // ── Nhật ký kết nối
        let log_path = middle_ellipsis(&connections.log_path.display().to_string(), 46);
        let copy_log = {
            let store = self.store.clone();
            copy_button("copy-log", "Sao chép đường dẫn file log")
                .on_click(move |_, _, cx| store.dispatch(Action::CopyLogPath, cx))
        };
        let log = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(field_label("Nhật ký kết nối", &p))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .h(px(44.))
                    .pl_3()
                    .pr_1()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(p.line)
                    .bg(p.surface)
                    .child(mono(log_path, 12.0, p.ink_soft))
                    .child(copy_log),
            )
            .child(hint(
                "Ghi lại mỗi lần thiết bị kết nối hoặc ngắt kết nối.",
                &p,
            ));

        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(div().flex().flex_col().gap_3().child(header).child(body))
            .child(log)
    }
}

/// Danh sách thiết bị, mới nhất ở trên; cuộn được khi có nhiều thiết bị.
fn device_list(devices: &[ConnectedDevice], p: &Palette) -> impl IntoElement {
    div()
        .id("devices-list")
        .flex()
        .flex_col()
        .max_h(px(264.))
        .overflow_y_scroll()
        .children(
            devices
                .iter()
                .enumerate()
                .map(|(index, device)| device_row(device, index == 0, p)),
        )
}

fn device_row(device: &ConnectedDevice, first: bool, p: &Palette) -> impl IntoElement {
    let row = div().flex().items_center().gap_3().py_3();
    // Đường kẻ mảnh giữa các hàng (không kẻ trên hàng đầu).
    let row = if first {
        row
    } else {
        row.border_t_1().border_color(p.line)
    };

    row.child(
        // Hạt đậu: thiết bị đang trực tuyến.
        div()
            .flex_shrink_0()
            .size(px(10.))
            .rounded_full()
            .bg(p.pea_strong),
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
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.ink)
                    .truncate()
                    .child(device.name.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(theme::CAPTION))
                    .text_color(p.ink_faint)
                    .child(device.kind.label())
                    .child(
                        div()
                            .font_family(theme::MONO_FONT)
                            .child(device.ip.to_string()),
                    ),
            ),
    )
    .child(
        div()
            .flex_shrink_0()
            .text_size(px(theme::CAPTION))
            .text_color(p.ink_faint)
            .child(elapsed_vi(device.connected_for())),
    )
}

/// Chưa có thiết bị: một vỏ đậu rỗng nét đứt, đang chờ những hạt đậu đầu tiên.
fn empty_state(status: ServerStatus, p: &Palette) -> impl IntoElement {
    let (title, body) = match status {
        ServerStatus::Running => (
            "Đang chờ thiết bị kết nối",
            "Nhập địa chỉ ở trên vào ứng dụng SFTP trên điện thoại hoặc máy tính khác.",
        ),
        ServerStatus::Starting => (
            "Đang khởi động server",
            "Thiết bị kết nối được ngay khi server sẵn sàng.",
        ),
        ServerStatus::Stopped | ServerStatus::Stopping => (
            "Chưa có thiết bị nào kết nối",
            "Bật server rồi nhập địa chỉ ở trên vào thiết bị khác.",
        ),
    };

    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_3()
        .py_6()
        .child(
            div()
                .w(px(88.))
                .h(px(32.))
                .rounded_full()
                .border_2()
                .border_dashed()
                .border_color(p.line_strong),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .max_w(px(320.))
                .child(
                    div()
                        .text_size(px(theme::BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink_soft)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(theme::SMALL))
                        .text_color(p.ink_faint)
                        .text_center()
                        .child(body),
                ),
        )
}
