//! Khối 1 — Server và địa chỉ kết nối: phần "hero" của cửa sổ.
//!
//! Từ trên xuống: công tắc vỏ đậu cùng trạng thái, địa chỉ để nhập vào thiết bị khác (kèm nút
//! sao chép), và ô chọn cổng. Toàn bộ dữ liệu đọc từ `AppState`, toàn bộ thao tác gửi thành Action.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{Disableable as _, IconName, Sizable as _};
use gpui_kit::{
    div, px, Context, Entity, FontWeight, IntoElement, ParentElement, Render, Styled, Window,
};

use crate::model::{Action, ServerStatus};
use crate::store::{Store, StoreExt};
use crate::ui::components::{
    copy_button, error_text, field_label, hint, mono, pod_switch, BoundInput, BoundInputConfig,
};
use crate::ui::theme;

pub struct ServerSection {
    store: Entity<Store>,
    port_input: BoundInput,
}

impl ServerSection {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Lấy giá trị khởi tạo trong một khối riêng để kết thúc mượn `cx` trước khi dùng tiếp.
        let (port_text, port_rev) = {
            let state = store.read(cx).state();
            (state.server.port_input.clone(), state.server.port_rev)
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
            // Nhấn Enter hoặc rời ô: chuẩn hoá hoặc hoàn tác nếu cổng chưa hợp lệ.
            Some(Action::CommitPort),
            Some(Action::CommitPort),
            window,
            cx,
        );

        Self { store, port_input }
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
        let port_error = server.port_error();

        // ── Công tắc vỏ đậu và trạng thái ──────────────────────────────────────
        let toggle = {
            let store = self.store.clone();
            pod_switch(status, &p)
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
                            .text_size(px(theme::HEADLINE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(status_color)
                            .child(status.label()),
                    )
                    .child(hint(status_hint(status), &p)),
            );

        // ── Địa chỉ kết nối ────────────────────────────────────────────────────
        // Khi server chưa chạy, địa chỉ mờ đi: vẫn sao chép được nhưng chưa dùng được.
        let url_color = if running { p.ink } else { p.ink_faint };
        let copy = {
            let store = self.store.clone();
            copy_button("copy-url", "Sao chép địa chỉ")
                .on_click(move |_, _, cx| store.dispatch(Action::CopyServerUrl, cx))
        };
        let address = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(field_label("Địa chỉ kết nối", &p))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(mono(server.url(), theme::HEADLINE, url_color))
                    .child(copy),
            );

        // ── Cổng ───────────────────────────────────────────────────────────────
        let step = |id: &'static str, icon: IconName, label: &'static str, delta: i32| {
            let store = self.store.clone();
            Button::new(id)
                .icon(icon)
                .ghost()
                .xsmall()
                .disabled(!port_editable)
                .tooltip(label)
                .accessibility_label(label)
                .on_click(move |_, _, cx| store.dispatch(Action::StepPort(delta), cx))
        };
        let stepper_border = if port_error.is_some() {
            p.danger
        } else {
            p.line_strong
        };
        let stepper = div()
            .flex()
            .items_center()
            .h(px(36.))
            .rounded_lg()
            .border_1()
            .border_color(stepper_border)
            .bg(p.surface)
            .child(step("port-dec", IconName::Minus, "Giảm cổng", -1))
            .child(
                Input::new(self.port_input.state())
                    .appearance(false)
                    .disabled(!port_editable)
                    .w(px(64.)),
            )
            .child(step("port-inc", IconName::Plus, "Tăng cổng", 1));

        // Lỗi nhập liệu được ưu tiên; nếu không có lỗi mà ô bị khoá thì giải thích vì sao.
        let note = if let Some(error) = port_error {
            Some(error_text(error.to_string(), &p).into_any_element())
        } else if !port_editable {
            Some(hint("Tắt server để đổi cổng.", &p).into_any_element())
        } else {
            None
        };
        let port = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(field_label("Cổng", &p))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(stepper)
                    .children(note),
            );

        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(hero)
            .child(address)
            .child(port)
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
