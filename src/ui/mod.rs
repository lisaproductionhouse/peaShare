//! Thành phần giao diện GPUI.
//!
//! * `theme`      — bảng màu, thang chữ, đồng bộ với gpui-component.
//! * `components` — thành phần dùng chung (công tắc vỏ đậu, ô nhập ràng buộc, thông báo...).
//! * `sections`   — từng khối chức năng; Phần 2 có khối Server, Phần 3 thêm các khối còn lại.
//! * `MainView`   — cửa sổ chính.
//! * `SmokeView`  — bảng kiểm tra thô của Phần 1, chỉ mở khi đặt biến môi trường
//!   `PEASHARE_DEBUG`; sẽ bị gỡ ở Phần 4.

pub mod components;
mod main_view;
mod sections;
mod smoke;
pub mod theme;

pub use main_view::MainView;
pub use smoke::SmokeView;
