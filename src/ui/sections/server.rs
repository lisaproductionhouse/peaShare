//! Khối 1 — Server và địa chỉ kết nối: phần "hero" của cửa sổ.
//!
//! Từ trên xuống: công tắc vỏ đậu cùng trạng thái, rồi MỘT hàng gồm "vé" địa chỉ kết nối (chiếm
//! phần rộng còn lại, đổi sang nền xanh nhạt khi server đang chạy) và bộ chỉnh cổng nằm sát bên
//! phải. Nếu cột quá hẹp, cổng tự xuống hàng dưới. Toàn bộ dữ liệu đọc từ `AppState`, toàn bộ
//! thao tác gửi thành Action.
//!
//! Không có dòng chữ lỗi cố định cho cổng (sẽ làm bố cục nhảy khi đang gõ dở): lúc gõ sai thì nhãn
//! và viền chuyển đỏ, lúc rời ô hoặc nhấn Enter thì model hoàn tác và báo lý do bằng thông báo.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{Disableable as _, IconName, Sizable as _};
use gpui_kit::{
    div, px, Context, Entity, FontWeight, IntoElement, ParentElement, Render, Styled, Window,
};

use crate::model::{Action, ServerStatus};
use crate::store::{Store, StoreExt};
use crate::ui::components::{
    copy_button, field_label, field_label_colored, hint, pod_switch, BoundInput, BoundInputConfig,
    Slide,
};
use crate::ui::theme;

/// Chiều cao chung của "vé" địa chỉ và bộ chỉnh cổng để hai khối đứng cân nhau trên một hàng.
const CONTROL_HEIGHT: f32 = 48.0;
/// Bề rộng tối thiểu của vé địa chỉ (vừa đủ chữ mono 18px của một địa chỉ IPv4 đầy đủ). Hàng chỉ
/// còn chỗ ít hơn mức này (cộng khoảng cách và ô cổng) thì ô cổng tự xuống dòng dưới.
const ADDRESS_MIN_WIDTH: f32 = 312.0;

pub struct ServerSection {
    store: Entity<Store>,
    port_input: BoundInput,
    /// Trạng thái đã vẽ ở khung hình trước, cùng điểm xuất phát và số thứ tự của hoạt ảnh công tắc.
    shown: ServerStatus,
    slide_from: ServerStatus,
    slide_epoch: u64,
}

impl ServerSection {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Lấy giá trị khởi tạo trong một khối riêng để kết thúc mượn `cx` trước khi dùng tiếp.
        let (port_text, port_rev, status) = {
            let state = store.read(cx).state();
            (
                state.server.port_input.clone(),
                state.server.port_rev,
                state.server.status,
            )
        };

        // Mỗi khi Store báo có thay đổi → vẽ lại khối này.
        cx.observe(&store, |_this, _store, cx| cx.notify()).detach();

        let port_input = BoundInput::new(
            BoundInputConfig {
                initial: &port_text,
                placeholder: "2222",
                masked: false,
                rev: port_rev,
            },
            store.clone(),
            Action::EditPort,
            // Nhấn Enter hoặc rời ô: chuẩn hoá, hoặc hoàn tác (kèm thông báo) nếu cổng chưa hợp lệ.
            Some(Action::CommitPort),
            Some(Action::CommitPort),
            window,
            cx,
        );

        Self {
            store,
            port_input,
            shown: status,
            slide_from: status,
            slide_epoch: 0,
        }
    }
}

impl Render for ServerSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Sao chép state để không giữ mượn `cx` trong lúc dựng cây phần tử.
        let state = self.store.read(cx).state().clone();
        let server = &state.server;

        // Khi *code* đổi giá trị ô cổng (hoàn tác cổng sai, bấm +/−), đẩy lại vào widget.
        self.port_input
            .sync(&server.port_input, server.port_rev, window, cx);

        let p = theme::palette(cx);
        let status = server.status;
        let running = status.is_running();
        let port_editable = server.can_edit_port();
        let port_invalid = server.port_error().is_some();

        // Hoạt ảnh công tắc: khi trạng thái đổi, ghi nhớ điểm xuất phát và tăng số thứ tự.
        if status != self.shown {
            self.slide_from = self.shown;
            self.shown = status;
            self.slide_epoch += 1;
        }
        let slide = Slide {
            from: self.slide_from,
            epoch: self.slide_epoch,
        };

        // ── Công tắc vỏ đậu và trạng thái ──────────────────────────────────────
        let toggle = {
            let store = self.store.clone();
            pod_switch(status, slide, &p)
                .on_click(move |_, _, cx| store.dispatch(Action::ToggleServer, cx))
        };
        let status_color = if running { p.pea_strong } else { p.ink };
        let hero = div()
            .flex()
            .items_center()
            .gap_5()
            .child(toggle)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(theme::DISPLAY))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(status_color)
                            .child(status.label()),
                    )
                    .child(hint(status_hint(status), &p)),
            );

        // ── "Vé" địa chỉ kết nối ───────────────────────────────────────────────
        // Khi server chưa chạy, địa chỉ mờ đi: vẫn sao chép được nhưng chưa dùng được. Khi chạy,
        // địa chỉ đậm lên và vé chuyển sang nền xanh nhạt.
        let (scheme_color, host_color, port_color) = if running {
            (p.ink_soft, p.ink, p.ink_soft)
        } else {
            (p.ink_faint, p.ink_faint, p.ink_faint)
        };
        let host_weight = if running {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        };
        let url = div()
            .flex()
            .items_center()
            .font_family(theme::MONO_FONT)
            .text_size(px(theme::ADDRESS))
            .child(div().text_color(scheme_color).child("sftp://"))
            .child(
                div()
                    .text_color(host_color)
                    .font_weight(host_weight)
                    .child(server.host.to_string()),
            )
            .child(
                div()
                    .text_color(port_color)
                    .child(format!(":{}", server.port)),
            );
        let copy = {
            let store = self.store.clone();
            copy_button("copy-url", "Sao chép địa chỉ")
                .on_click(move |_, _, cx| store.dispatch(Action::CopyServerUrl, cx))
        };
        let (ticket_fill, ticket_line) = if running {
            (p.pea_wash, p.pea_strong)
        } else {
            (p.surface, p.line_strong)
        };
        let ticket = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .h(px(CONTROL_HEIGHT))
            .pl_3()
            .pr_1()
            .rounded(px(12.))
            .border_1()
            .border_color(ticket_line)
            .bg(ticket_fill)
            .child(url)
            .child(copy);
        // `flex_1`: vé giãn ra chiếm hết phần rộng mà bộ chỉnh cổng không dùng. `min_w` là bề rộng
        // tối thiểu, đồng thời là ngưỡng để hàng xuống dòng khi quá hẹp.
        let address = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(ADDRESS_MIN_WIDTH))
            .gap_2()
            .child(field_label("Địa chỉ kết nối", &p))
            .child(ticket);

        // ── Cổng ───────────────────────────────────────────────────────────────
        let step = |id: &'static str, icon: IconName, label: &'static str, delta: i32| {
            let store = self.store.clone();
            // Khi cổng bị khoá, lời giải thích nằm ở tooltip (không còn chỗ cho dòng chữ riêng).
            let tip = if port_editable {
                label
            } else {
                "Tắt server để đổi cổng"
            };
            Button::new(id)
                .icon(icon)
                .ghost()
                .small()
                .disabled(!port_editable)
                .tooltip(tip)
                .accessibility_label(label)
                .on_click(move |_, _, cx| store.dispatch(Action::StepPort(delta), cx))
        };
        // Đang gõ sai: nhãn và viền chuyển đỏ (lý do được báo khi rời ô).
        let (port_label_color, stepper_border) = if port_invalid {
            (p.danger, p.danger)
        } else {
            (p.ink_soft, p.line_strong)
        };
        let stepper = div()
            .flex()
            .items_center()
            .h(px(CONTROL_HEIGHT))
            .px_1()
            .rounded(px(12.))
            .border_1()
            .border_color(stepper_border)
            .bg(p.surface)
            .child(step("port-dec", IconName::Minus, "Giảm cổng", -1))
            .child(
                Input::new(self.port_input.state())
                    .appearance(false)
                    .disabled(!port_editable)
                    .w(px(60.)),
            )
            .child(step("port-inc", IconName::Plus, "Tăng cổng", 1));
        let port = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap_2()
            .child(field_label_colored("Cổng", port_label_color))
            .child(stepper);

        // Địa chỉ và cổng chung một hàng; hàng hẹp quá thì cổng tự xuống dòng.
        let connect = div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap_3()
            .child(address)
            .child(port);

        div().flex().flex_col().gap_6().child(hero).child(connect)
    }
}

/// Dòng giải thích dưới trạng thái, nói điều người dùng nên làm tiếp theo.
fn status_hint(status: ServerStatus) -> &'static str {
    match status {
        ServerStatus::Stopped => "Bật server để các thiết bị khác trong mạng có thể kết nối.",
        ServerStatus::Starting => "Đang mở cổng, vui lòng chờ một chút.",
        ServerStatus::Running => "Nhập địa chỉ bên dưới vào ứng dụng SFTP trên thiết bị khác.",
        ServerStatus::Stopping => "Đang ngắt các kết nối.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_status_has_a_hint() {
        for status in [
            ServerStatus::Stopped,
            ServerStatus::Starting,
            ServerStatus::Running,
            ServerStatus::Stopping,
        ] {
            assert!(!status_hint(status).is_empty());
        }
    }
}
