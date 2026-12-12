//! Khối 2 — Tài khoản đăng nhập.
//!
//! Hai ô nhập (tên đăng nhập, mật khẩu) ràng buộc với state qua `BoundInput`, nút hiện/ẩn và sao
//! chép nằm ngay trong ô, kèm nút tạo mật khẩu ngẫu nhiên và nút lưu. Nút Lưu chỉ bật khi có thay
//! đổi hợp lệ; nhấn Enter trong ô nhập cũng lưu.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{Disableable as _, IconName, Sizable as _};
use gpui_kit::{
    div, px, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
};

use crate::model::Action;
use crate::store::{Store, StoreExt};
use crate::ui::components::{
    copy_button, error_text, field_label, hint, icon_button, section_title, BoundInput,
    BoundInputConfig,
};
use crate::ui::theme;

pub struct AccountSection {
    store: Entity<Store>,
    username: BoundInput,
    password: BoundInput,
}

impl AccountSection {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Lấy giá trị khởi tạo trong một khối riêng để kết thúc mượn `cx` trước khi dùng tiếp.
        let (user_text, user_rev, pass_text, pass_rev, visible) = {
            let account = &store.read(cx).state().account;
            (
                account.username_input.clone(),
                account.username_rev,
                account.password_input.clone(),
                account.password_rev,
                account.password_visible,
            )
        };

        cx.observe(&store, |_this, _store, cx| cx.notify()).detach();

        let username = BoundInput::new(
            BoundInputConfig {
                initial: &user_text,
                placeholder: "Tên đăng nhập",
                masked: false,
                rev: user_rev,
            },
            store.clone(),
            Action::EditUsername,
            Some(Action::SaveAccount),
            None,
            window,
            cx,
        );
        let password = BoundInput::new(
            BoundInputConfig {
                initial: &pass_text,
                placeholder: "Mật khẩu",
                masked: !visible,
                rev: pass_rev,
            },
            store.clone(),
            Action::EditPassword,
            Some(Action::SaveAccount),
            None,
            window,
            cx,
        );

        Self {
            store,
            username,
            password,
        }
    }
}

impl Render for AccountSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.store.read(cx).state().clone();
        let account = &state.account;

        // Khi *code* đổi nội dung hoặc chế độ che của ô (tạo mật khẩu, nút hiện/ẩn), đẩy vào widget.
        self.username
            .sync(&account.username_input, account.username_rev, window, cx);
        self.password
            .sync(&account.password_input, account.password_rev, window, cx);
        self.password
            .sync_masked(!account.password_visible, window, cx);

        let p = theme::palette(cx);

        // ── Nút nằm trong ô nhập
        let copy_user = {
            let store = self.store.clone();
            copy_button("copy-username", "Sao chép tên đăng nhập")
                .on_click(move |_, _, cx| store.dispatch(Action::CopyUsername, cx))
        };
        let (eye_icon, eye_label) = if account.password_visible {
            (IconName::EyeOff, "Ẩn mật khẩu")
        } else {
            (IconName::Eye, "Hiện mật khẩu")
        };
        let toggle_eye = {
            let store = self.store.clone();
            icon_button("toggle-password", eye_icon, eye_label).on_click(move |_, _, cx| {
                store.dispatch(Action::TogglePasswordVisibility, cx)
            })
        };
        let copy_pass = {
            let store = self.store.clone();
            copy_button("copy-password", "Sao chép mật khẩu")
                .on_click(move |_, _, cx| store.dispatch(Action::CopyPassword, cx))
        };

        // ── Hai trường nhập, lỗi (nếu có) hiện ngay bên dưới
        let username_field = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(field_label("Tên đăng nhập", &p))
            .child(
                Input::new(self.username.state())
                    .w_full()
                    .suffix(copy_user),
            )
            .children(
                account
                    .username_error()
                    .map(|error| error_text(error.to_string(), &p)),
            );
        let password_field = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(field_label("Mật khẩu", &p))
            .child(
                Input::new(self.password.state()).w_full().suffix(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(toggle_eye)
                        .child(copy_pass),
                ),
            )
            .children(
                account
                    .password_error()
                    .map(|error| error_text(error.to_string(), &p)),
            );

        // ── Hành động
        let generate = {
            let store = self.store.clone();
            Button::new("gen-password")
                .ghost()
                .small()
                .label("Tạo mật khẩu ngẫu nhiên")
                .on_click(move |_, _, cx| store.dispatch(Action::GeneratePassword, cx))
        };
        let save = {
            let store = self.store.clone();
            Button::new("save-account")
                .primary()
                .label("Lưu tài khoản")
                .disabled(!account.can_save())
                .on_click(move |_, _, cx| store.dispatch(Action::SaveAccount, cx))
        };
        let actions = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(generate)
            .child(save);

        // ── Ghi chú: luôn nhắc thay đổi chỉ áp dụng cho kết nối mới; thêm chấm xanh khi chưa lưu
        let note = if account.is_dirty() {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_shrink_0()
                        .size(px(8.))
                        .rounded_full()
                        .bg(p.pea_strong),
                )
                .child(hint(
                    "Có thay đổi chưa lưu. Chỉ áp dụng cho các kết nối mới.",
                    &p,
                ))
                .into_any_element()
        } else {
            hint("Thay đổi tài khoản chỉ áp dụng cho các kết nối mới.", &p).into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(section_title("Tài khoản đăng nhập", &p))
                    .child(hint("Thiết bị khác dùng thông tin này để kết nối.", &p)),
            )
            .child(username_field)
            .child(password_field)
            .child(actions)
            .child(note)
    }
}
