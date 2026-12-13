//! Ô nhập "ràng buộc" với state của ứng dụng.
//!
//! GPUI không có ô nhập kiểu *controlled*: văn bản nằm trong `InputState` của widget. `BoundInput`
//! bọc một `InputState` và giữ nó khớp với `AppState` theo hai chiều:
//!
//! * Người dùng gõ → `InputEvent::Change` → gửi một `Action` (ví dụ `EditPort(text)`) vào Store.
//! * Code đổi giá trị (tạo mật khẩu, hoàn tác cổng sai) → model tăng `Rev` → view gọi
//!   [`BoundInput::sync`] mỗi lần vẽ; thấy `Rev` khác lần trước thì đẩy lại text vào widget.
//!
//! Gõ phím không tăng `Rev` nên text người dùng đang gõ không bao giờ bị ghi đè ngược.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};

use crate::model::{Action, Rev};
use crate::store::{Store, StoreExt};

/// Giá trị khởi tạo của ô nhập.
pub struct BoundInputConfig<'a> {
    pub initial: &'a str,
    pub placeholder: &'a str,
    /// Che ký tự (ô mật khẩu).
    pub masked: bool,
    /// `Rev` hiện tại trong state, để lần `sync` đầu không ghi đè vô ích.
    pub rev: Rev,
}

pub struct BoundInput {
    state: Entity<InputState>,
    synced_rev: Rev,
    masked: bool,
    _subscription: Subscription,
}

impl BoundInput {
    /// Tạo ô nhập thuộc view `V`.
    ///
    /// * `on_change` biến văn bản vừa gõ thành Action (ví dụ `Action::EditPort`).
    /// * `on_enter` / `on_blur`: Action gửi khi nhấn Enter / khi ô mất focus (nếu có).
    pub fn new<V: 'static>(
        config: BoundInputConfig<'_>,
        store: Entity<Store>,
        on_change: fn(String) -> Action,
        on_enter: Option<Action>,
        on_blur: Option<Action>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Self {
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(config.initial.to_string())
                .placeholder(config.placeholder.to_string())
                .masked(config.masked)
        });

        let subscription = cx.subscribe_in(
            &state,
            window,
            move |_view: &mut V, input, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();
                    store.dispatch(on_change(text), cx);
                }
                InputEvent::PressEnter { .. } => {
                    if let Some(action) = &on_enter {
                        store.dispatch(action.clone(), cx);
                    }
                }
                InputEvent::Blur => {
                    if let Some(action) = &on_blur {
                        store.dispatch(action.clone(), cx);
                    }
                }
                _ => {}
            },
        );

        Self {
            state,
            synced_rev: config.rev,
            masked: config.masked,
            _subscription: subscription,
        }
    }

    /// Entity của widget, để dựng `Input::new(bound.state())`.
    pub fn state(&self) -> &Entity<InputState> {
        &self.state
    }

    /// Bật/tắt che ký tự (ô mật khẩu) khi `masked` khác lần trước.
    pub fn sync_masked(&mut self, masked: bool, window: &mut Window, cx: &mut App) {
        if self.masked == masked {
            return;
        }
        self.masked = masked;
        self.state
            .update(cx, |input, cx| input.set_masked(masked, window, cx));
    }

    /// Đẩy `value` vào widget nếu code (không phải người dùng) vừa đổi nó, tức `rev` khác lần
    /// trước. Gọi ở đầu `render` của view sở hữu.
    pub fn sync(&mut self, value: &str, rev: Rev, window: &mut Window, cx: &mut App) {
        if self.synced_rev == rev {
            return;
        }
        self.synced_rev = rev;
        let value = value.to_string();
        self.state
            .update(cx, |input, cx| input.set_value(value, window, cx));
    }
}
