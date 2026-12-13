//! Công tắc "vỏ đậu" — chi tiết nhận diện duy nhất của giao diện.
//!
//! Vỏ là đường chạy hình viên thuốc, hạt đậu là hình tròn trượt trong đó:
//!
//! * Đã dừng: vỏ rỗng nhạt, hạt đậu xỉn nằm bên trái.
//! * Đang khởi động/dừng: hạt đậu về giữa và quay vòng chờ (công tắc tạm khoá).
//! * Đang chạy: vỏ xanh đậm, hạt đậu sáng nằm bên phải.
//!
//! Khi trạng thái đổi, hạt đậu trượt sang vị trí mới và màu vỏ chuyển dần (khoảng 0,24 giây).
//! Hoạt ảnh chạy lại mỗi khi `Slide::epoch` thay đổi.
//!
//! Dựng trên `Button` của gpui-component (biến thể `text`, không đệm) để có sẵn vòng focus và
//! phím Enter/Space; phần hình ảnh là các `div` tự vẽ.

use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::Disableable as _;
use gpui_kit::{
    div, ease_in_out, px, Animation, AnimationExt as _, ParentElement, SharedString, Styled,
};

use crate::model::ServerStatus;
use crate::ui::theme::{color, mix, Palette, Tokens};

const TRACK_WIDTH: f32 = 92.0;
const TRACK_HEIGHT: f32 = 48.0;
const BORDER: f32 = 2.0;
const KNOB: f32 = 36.0;
/// Khe hở giữa hạt đậu và mép trong của vỏ.
const INSET: f32 = 3.0;
const SLIDE: Duration = Duration::from_millis(240);

/// Thông tin để dựng hoạt ảnh chuyển trạng thái.
#[derive(Debug, Clone, Copy)]
pub struct Slide {
    /// Trạng thái ngay trước trạng thái hiện tại (điểm xuất phát của hoạt ảnh).
    pub from: ServerStatus,
    /// Tăng mỗi khi trạng thái đổi: id mới thì hoạt ảnh chạy lại từ đầu.
    pub epoch: u64,
}

/// Bộ màu của công tắc ở một trạng thái (dạng `0xRRGGBB` để nội suy được).
#[derive(Clone, Copy)]
struct Look {
    track: u32,
    line: u32,
    knob: u32,
}

fn look(t: &Tokens, status: ServerStatus) -> Look {
    match status {
        ServerStatus::Stopped => Look {
            track: t.pod_off,
            line: t.pod_off_line,
            knob: t.pea_off,
        },
        ServerStatus::Starting | ServerStatus::Stopping => Look {
            track: t.pod_busy,
            line: t.pea_busy,
            knob: t.pea_busy,
        },
        ServerStatus::Running => Look {
            track: t.pod_on,
            line: t.pod_on_line,
            knob: t.pea_on,
        },
    }
}

/// Toạ độ ngang của hạt đậu, tính từ mép trái bên trong của vỏ.
fn knob_x(status: ServerStatus) -> f32 {
    let travel = TRACK_WIDTH - 2.0 * BORDER - 2.0 * INSET - KNOB;
    match status {
        ServerStatus::Stopped => INSET,
        ServerStatus::Starting | ServerStatus::Stopping => INSET + travel / 2.0,
        ServerStatus::Running => INSET + travel,
    }
}

/// Công tắc phản ánh `status`. Người gọi gắn `.on_click(...)` để gửi `Action::ToggleServer`.
pub fn pod_switch(status: ServerStatus, slide: Slide, p: &Palette) -> Button {
    let busy = status.is_transitioning();
    let from = look(&p.tokens, slide.from);
    let to = look(&p.tokens, status);
    let (x_from, x_to) = (knob_x(slide.from), knob_x(status));
    let animation = || Animation::new(SLIDE).with_easing(ease_in_out);

    // Hạt đậu: định vị tuyệt đối trong vỏ, trượt và đổi màu theo tiến độ `t` (0.0 → 1.0).
    let knob = div()
        .absolute()
        .top(px((TRACK_HEIGHT - 2.0 * BORDER - KNOB) / 2.0))
        .size(px(KNOB))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center();
    let knob = if busy {
        knob.child(Spinner::new().color(p.on_pea))
    } else {
        knob
    };
    let knob = knob.with_animation(
        SharedString::from(format!("pod-knob-{}", slide.epoch)),
        animation(),
        move |knob, t| {
            knob.left(px(x_from + (x_to - x_from) * t))
                .bg(color(mix(from.knob, to.knob, t)))
        },
    );

    // Vỏ: nền và viền chuyển màu theo cùng tiến độ.
    let track = div()
        .relative()
        .w(px(TRACK_WIDTH))
        .h(px(TRACK_HEIGHT))
        .rounded_full()
        .border_2()
        .child(knob)
        .with_animation(
            SharedString::from(format!("pod-track-{}", slide.epoch)),
            animation(),
            move |track, t| {
                track
                    .bg(color(mix(from.track, to.track, t)))
                    .border_color(color(mix(from.line, to.line, t)))
            },
        );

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
        .child(track)
}
