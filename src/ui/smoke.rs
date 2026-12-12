//! Khung kiểm tra tạm thời của Phần 1.
//!
//! Một bảng điều khiển thô nối vào Store, cho phép bấm thử MỌI Action trên cửa sổ thật để
//! chứng minh lớp dữ liệu + backend giả lập hoạt động trước khi dựng giao diện đẹp ở Phần 2.
//! Không có ý định giữ lại: sẽ bị thay bằng giao diện hoàn chỉnh.

use std::path::PathBuf;

use gpui_kit::{
    div, rgb, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window,
};

use crate::model::{Action, DroppedPath, ServerStatus, ToastKind};
use crate::store::{Store, StoreExt};

pub struct SmokeView {
    store: Entity<Store>,
}

impl SmokeView {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        // Mỗi khi Store báo có thay đổi → vẽ lại.
        cx.observe(&store, |_this, _store, cx| cx.notify()).detach();
        Self { store }
    }

    /// Nút bấm thô: gửi `action` vào Store khi được nhấn.
    fn button(&self, id: &'static str, label: &'static str, action: Action) -> impl IntoElement {
        let store = self.store.clone();
        div()
            .id(id)
            .px_3()
            .py_1()
            .rounded_md()
            .bg(rgb(0x2c3348))
            .cursor_pointer()
            .child(label)
            .on_click(move |_event, _window, cx| store.dispatch(action.clone(), cx))
    }
}

impl Render for SmokeView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Sao chép state để không giữ mượn `cx` trong lúc dựng cây phần tử.
        let state = self.store.read(cx).state().clone();
        let server = &state.server;
        let account = &state.account;
        let share = &state.share;
        let connections = &state.connections;

        let dot_color = match server.status {
            ServerStatus::Running => 0x3ecf8e,
            ServerStatus::Starting | ServerStatus::Stopping => 0xf5b94a,
            ServerStatus::Stopped => 0x8a93a8,
        };
        let toggle_label = if server.status.is_running() {
            "Tắt server"
        } else {
            "Bật server"
        };
        let dirty_note = if account.is_dirty() {
            "Có thay đổi chưa lưu"
        } else {
            "Đã lưu"
        };

        // ── Khối 1: server và địa chỉ kết nối
        let server_section = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().size_3().rounded_full().bg(rgb(dot_color)))
                    .child(server.status.label())
                    .child(self.button("toggle-server", toggle_label, Action::ToggleServer)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(server.url())
                    .child(self.button("copy-url", "Sao chép địa chỉ", Action::CopyServerUrl)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(format!("Cổng: {}", server.port_input))
                    .child(self.button("port-minus", "−", Action::StepPort(-1)))
                    .child(self.button("port-plus", "+", Action::StepPort(1)))
                    .children(
                        server
                            .port_error()
                            .map(|error| div().text_color(rgb(0xff6b6b)).child(error.to_string())),
                    ),
            );

        // ── Khối 2: tài khoản đăng nhập
        let account_section = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(format!("Tên đăng nhập: {}", account.username_input))
            .child(format!("Mật khẩu: {}", account.display_password()))
            .child(dirty_note)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(self.button(
                        "gen-password",
                        "Tạo mật khẩu ngẫu nhiên",
                        Action::GeneratePassword,
                    ))
                    .child(self.button(
                        "toggle-password",
                        "Hiện/ẩn mật khẩu",
                        Action::TogglePasswordVisibility,
                    ))
                    .child(self.button("save-account", "Lưu tài khoản", Action::SaveAccount))
                    .child(self.button(
                        "copy-username",
                        "Sao chép tên đăng nhập",
                        Action::CopyUsername,
                    ))
                    .child(self.button(
                        "copy-password",
                        "Sao chép mật khẩu",
                        Action::CopyPassword,
                    )),
            );

        // ── Khối 3: thư mục chia sẻ
        let drop_dir = Action::PathsDropped(vec![DroppedPath {
            path: PathBuf::from("D:/Anh/Du lich"),
            is_dir: true,
        }]);
        let drop_file = Action::PathsDropped(vec![DroppedPath {
            path: PathBuf::from("D:/Anh/ghi-chu.txt"),
            is_dir: false,
        }]);
        let share_section = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(format!("Thư mục chia sẻ: {}", share.display_path()))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(self.button("pick-folder", "Chọn thư mục…", Action::PickFolder))
                    .child(self.button("sim-drop-dir", "Mô phỏng thả thư mục", drop_dir))
                    .child(self.button("sim-drop-file", "Mô phỏng thả tệp", drop_file)),
            );

        // ── Khối 4: kết nối và nhật ký
        let connections_section = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(format!("Đang kết nối: {}", connections.count_label()))
            .children(connections.devices.iter().map(|device| {
                div().child(format!(
                    "{}, {}, {}",
                    device.name,
                    device.ip,
                    device.kind.label()
                ))
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(format!("File log: {}", connections.log_path.display()))
                    .child(self.button("copy-log", "Sao chép đường dẫn", Action::CopyLogPath)),
            );

        // ── Thông báo (toast)
        let toast_rows = state.toasts.as_slice().iter().map(|toast| {
            let color = match toast.kind {
                ToastKind::Success => 0x3ecf8e,
                ToastKind::Info => 0x6ea8fe,
                ToastKind::Warning => 0xf5b94a,
                ToastKind::Error => 0xff6b6b,
            };
            div().text_color(rgb(color)).child(toast.message.clone())
        });
        let toasts_section = div().flex().flex_col().gap_1().children(toast_rows);

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_6()
            .bg(rgb(0x151821))
            .text_color(rgb(0xe8ebf3))
            .text_sm()
            .child(
                div()
                    .text_lg()
                    .child("peaShare — Phần 1/4: khung kiểm tra lớp dữ liệu (tạm thời)"),
            )
            .child(server_section)
            .child(account_section)
            .child(share_section)
            .child(connections_section)
            .child(toasts_section)
    }
}
