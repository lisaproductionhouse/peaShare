//! # peaShare
//!
//! Ứng dụng desktop chia sẻ thư mục qua mạng LAN bằng SFTP.
//!
//! Giai đoạn hiện tại: hoàn thiện lớp giao diện với dữ liệu giả lập; lõi SFTP ghép sau.
//! Vì vậy mã nguồn được chia thành các tầng độc lập:
//!
//! ```text
//! model/     Thuần Rust: state, action, effect, quy tắc cập nhật   (không biết GPUI)
//! backend/   Adapter nối lõi SFTP — hiện là bản giả lập            (không biết GPUI)
//! store.rs   Keo dính GPUI: Entity<Store>, chạy Effect             (feature "gui")
//! ui/        View và component GPUI                                 (feature "gui")
//! ```
//!
//! Mọi chỗ cần ghép backend thật đều được đánh dấu `BACKEND-HOOK(<tên>)`.
//! Liệt kê toàn bộ bằng: `grep -rn "BACKEND-HOOK" src/`.

#![forbid(unsafe_code)]

pub mod backend;
pub mod model;

#[cfg(feature = "gui")]
pub mod store;
#[cfg(feature = "gui")]
pub mod ui;
