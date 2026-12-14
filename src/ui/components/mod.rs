//! Thành phần giao diện dùng chung.
//!
//! Hầu hết là hàm trả về phần tử (không phải struct) cho đơn giản: nhận bảng màu [`Palette`] và
//! dữ liệu cần hiển thị, trả về thứ có thể `.child(...)` thẳng vào cây phần tử. Hàm nào trả về
//! `Button` thì để người gọi tự gắn `.on_click(...)`, nhờ vậy component không cần biết Store.
//!
//! [`Palette`]: crate::ui::theme::Palette

mod bound_input;
mod controls;
mod dropzone;
mod panel;
mod pod_switch;
mod text;
mod toast_host;

pub use bound_input::{BoundInput, BoundInputConfig};
pub use controls::{copy_button, icon_button};
pub use dropzone::drop_overlay;
pub use panel::{divider, sheet};
pub use pod_switch::{pod_switch, Slide};
pub use text::{error_text, field_label, field_label_colored, hint, mono, section_title};
pub use toast_host::toast_host;
