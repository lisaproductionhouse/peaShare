//! Khối 4 — Thiết bị đang kết nối và nhật ký kết nối.
//!
//! Mỗi thiết bị (một địa chỉ IP) là một "hạt đậu" (chấm xanh) kèm tên, loại máy, địa chỉ IP và
//! thời gian đã kết nối. Thiết bị đã ngắt kết nối vẫn được giữ lại với chấm xám và nhãn "đã ngắt
//! kết nối". Khi đang truyền hoặc vừa truyền xong, hàng có thêm một dòng tốc độ trung bình và tổng
//! kết đợt truyền. Khi chưa có thiết bị nào, hiện một vỏ đậu rỗng nét đứt cùng lời hướng dẫn tuỳ
//! theo trạng thái server. Phía dưới là đường dẫn file nhật ký với nút sao chép.

use std::time::Duration;

use gpui_kit::{
    div, px, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Task, Window,
};

use crate::model::{
    Action, ConnectedDevice, ConnectionsState, DeviceActivity, DeviceLive, ServerStatus,
};
use crate::store::{Store, StoreExt};
use crate::ui::components::{copy_button, field_label, hint, mono, section_title};
use crate::ui::format::{current_file_line_vi, elapsed_vi, middle_ellipsis, transfer_line_vi};
use crate::ui::theme::{self, Palette};

/// Chu kỳ vẽ lại để nhãn "vừa xong", "3 phút trước" luôn đúng.
const REFRESH_EVERY: Duration = Duration::from_secs(15);

/// Chiều cao CỐ ĐỊNH của khu vực danh sách (vừa đủ 3 thiết bị). Cố định để khối Nhật ký bên dưới
/// không trượt lên xuống mỗi khi có thiết bị kết nối hoặc ngắt kết nối; nhiều hơn thì cuộn.
const DEVICES_HEIGHT: f32 = 196.0;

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
            device_list(connections, &p).into_any_element()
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
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(header)
                    .child(div().h(px(DEVICES_HEIGHT)).child(body)),
            )
            .child(log)
    }
}

/// Danh sách thiết bị, mới nhất ở trên; cuộn được khi có nhiều thiết bị.
fn device_list(connections: &ConnectionsState, p: &Palette) -> impl IntoElement {
    div()
        .id("devices-list")
        .size_full()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .children(
            connections
                .devices
                .iter()
                .enumerate()
                .map(|(index, device)| {
                    device_row(device, &connections.live(device.id), index == 0, p)
                }),
        )
}

fn device_row(
    device: &ConnectedDevice,
    live: &DeviceLive,
    first: bool,
    p: &Palette,
) -> impl IntoElement {
    let row = div().flex().items_center().gap_3().py_3();
    // Đường kẻ mảnh giữa các hàng (không kẻ trên hàng đầu).
    let row = if first {
        row
    } else {
        row.border_t_1().border_color(p.line)
    };

    // Hạt đậu xanh: đang trực tuyến. Chấm xám và chữ nhạt hơn: đã ngắt kết nối.
    let (dot_color, name_color) = if live.online {
        (p.pea_strong, p.ink)
    } else {
        (p.line_strong, p.ink_soft)
    };

    // Dòng truyền tải (chỉ có khi đang truyền hoặc vừa truyền xong): xanh khi đã xong.
    let transfer = transfer_line_vi(&live.activity).map(|text| {
        let color = match live.activity {
            DeviceActivity::Finished(_) => p.pea_strong,
            _ => p.ink_soft,
        };
        div()
            .text_size(px(theme::CAPTION))
            .text_color(color)
            .truncate()
            .child(text)
    });

    // Dòng file đang truyền, ví dụ `video.mp4 — 45,2 MB / 120,0 MB`. Có suốt lúc đang truyền; khi
    // tạm không có file nào đang mở (giữa hai file, hoặc lúc chờ chốt đợt) vẫn giữ một dòng trống
    // (dấu cách không ngắt dòng) để hàng không co giãn liên tục. Khi truyền xong, dòng này biến mất
    // và chỉ còn dòng tổng kết ở trên.
    let current_file = matches!(live.activity, DeviceActivity::Active(_)).then(|| {
        let text = current_file_line_vi(&live.activity).unwrap_or_else(|| "\u{a0}".to_string());
        div()
            .text_size(px(theme::CAPTION))
            .text_color(p.ink_soft)
            .truncate()
            .child(text)
    });

    // Bên phải: đã kết nối bao lâu, hoặc đã ngắt kết nối bao lâu.
    let since = if live.online {
        device.connected_for()
    } else {
        live.offline_for().unwrap_or_default()
    };

    row.child(
        div()
            .flex_shrink_0()
            .size(px(10.))
            .rounded_full()
            .bg(dot_color),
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
                    .text_color(name_color)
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
                    )
                    .children((!live.online).then_some("· đã ngắt kết nối")),
            )
            .children(transfer)
            .children(current_file),
    )
    .child(
        div()
            .flex_shrink_0()
            .text_size(px(theme::CAPTION))
            .text_color(p.ink_faint)
            .child(elapsed_vi(since)),
    )
}

/// Chưa có thiết bị: một vỏ đậu rỗng nét đứt, đang chờ những hạt đậu đầu tiên.
fn empty_state(status: ServerStatus, p: &Palette) -> impl IntoElement {
    let (title, body) = match status {
        ServerStatus::Running => (
            "Đang chờ thiết bị kết nối",
            "Nhập địa chỉ ở trên vào ứng dụng SFTP của thiết bị khác.",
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
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .child(
            div()
                .w(px(80.))
                .h(px(28.))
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
                .max_w(px(400.))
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
