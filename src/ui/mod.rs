//! Thành phần giao diện GPUI.
//!
//! * `theme`      — bảng màu sáng/tối, thang chữ, đồng bộ với gpui-component và với hệ điều hành.
//! * `format`     — định dạng chữ hiển thị (rút gọn đường dẫn, "3 phút trước").
//! * `components` — thành phần dùng chung (công tắc vỏ đậu, ô nhập ràng buộc, thông báo...).
//! * `sections`   — bốn khối chức năng: Server, Thiết bị và nhật ký, Tài khoản, Thư mục chia sẻ.
//! * `MainView`   — cửa sổ chính, ghép các khối thành bố cục hai cột.

pub mod components;
mod format;
mod main_view;
mod sections;
pub mod theme;

pub use main_view::MainView;
