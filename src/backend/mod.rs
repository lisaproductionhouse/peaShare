//! Các adapter nối UI với lõi SFTP.
//!
//! Hiện chỉ có [`MockBackend`] (mô phỏng). Khi làm lõi SFTP thật, thêm một module mới (ví dụ
//! `sftp.rs`) với struct implement `model::Backend`, rồi đổi **một dòng** trong [`create`].

mod mock;

use std::sync::Arc;

use crate::model::{Backend, EventSink};

pub use mock::MockBackend;

/// Tạo backend dùng cho ứng dụng.
///
/// BACKEND-HOOK(factory): ĐIỂM THAY THẾ DUY NHẤT. Giai đoạn ghép lõi SFTP, trả về
/// `Arc::new(SftpBackend::new(sink))` thay cho `MockBackend`. Model, Store và UI không phải sửa.
pub fn create(sink: EventSink) -> Arc<dyn Backend> {
    Arc::new(MockBackend::new(sink))
}
