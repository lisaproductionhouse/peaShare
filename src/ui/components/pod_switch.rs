//! Công tắc "vỏ đậu" — chi tiết nhận diện duy nhất của giao diện.
//!
//! Vỏ là đường chạy hình viên thuốc, hạt đậu là hình tròn trượt trong đó:
//!
//! * Đã dừng: vỏ rỗng nhạt, hạt đậu xỉn nằm bên trái.
//! * Đang khởi động/dừng: hạt đậu về giữa và quay vòng chờ (công tắc tạm khoá).
//! * Đang chạy: vỏ xanh đậm, hạt đậu sáng nằm bên phải.
//!
//! Dựng trên `Button` của gpui-component (biến thể `text`, không đệm) để có sẵn vòng focus và
//! phím Enter/Space; phần hình ảnh là các `div` tự vẽ.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::Disableable as _;
use gpui_kit::{div, px, ParentElement, Styled};

use crate::model::ServerStatus;
use crate::ui::theme::Palette;

const TRACK_WIDTH: f32 = 84.0;
const TRACK_HEIGHT: f32 = 44.0;
const KNOB: f32 = 32.0;
const INSET: f32 = 4.0;

/// Công tắc phản ánh `status`. Người gọi gắn `.on_click(...)` để gửi `Action::ToggleServer`.
pub fn pod_switch(status: ServerStatus, p: &Palette) -> Button {
    let busy = status.is_transitioning();

    let (track_fill, track_line, knob_fill) = match status {
        ServerStatus::Stopped => (p.pod_off, p.pod_off_line, p.pea_off),
        ServerStatus::Starting | ServerStatus::Stopping => (p.pod_busy, p.pea_busy, p.pea_busy),
        ServerStatus::Running => (p.pod_on, p.pod_on_line, p.pea_on),
    };

    let track = div()
        .w(px(TRACK_WIDTH))
        .h(px(TRACK_HEIGHT))
        .px(px(INSET))
        .rounded_full()
        .border_2()
        .border_color(track_line)
        .bg(track_fill)
        .flex()
        .items_center();
    // Hạt đậu ở đầu trái, giữa hoặc đầu phải tuỳ trạng thái.
    let track = match status {
        ServerStatus::Stopped => track.justify_start(),
        ServerStatus::Starting | ServerStatus::Stopping => track.justify_center(),
        ServerStatus::Running => track.justify_end(),
    };

    let knob = div()
        .size(px(KNOB))
        .rounded_full()
        .bg(knob_fill)
        .flex()
        .items_center()
        .justify_center();
    let knob = if busy {
        knob.text_color(p.on_pea).child(Spinner::new())
    } else {
        knob
    };

    Button::new("server-power")
        .text()
        .rounded(px(TRACK_HEIGHT))
        .w(px(TRACK_WIDTH))
        .h(px(TRACK_HEIGHT))
        .disabled(busy)
        .toggled(status.is_running())
        .accessibility_label(if status.is_running() {
            "Tắt server"
        } else {
            "Bật server"
        })
        .child(track.child(knob))
}
