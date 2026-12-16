//! Các adapter nối UI với lõi SFTP.
//!
//! * [`SftpBackend`] — lõi SFTP thật (SSH + SFTP, đọc/ghi `data/` cạnh file thực thi).
//! * [`MockBackend`] — bản mô phỏng, giữ lại để phát triển/thử giao diện và cho test của model.
//!
//! Hai điểm nối duy nhất với phần còn lại của app: [`create`] (dựng backend) và
//! [`initial_state`] (dữ liệu khởi tạo thật thay cho dữ liệu giả lập).

mod bootstrap;
mod filelog;
mod mock;
mod netinfo;
mod persist;
mod sftp;
mod storage;

use std::sync::Arc;

use crate::model::{AppState, Backend, EventSink};

pub use mock::MockBackend;
pub use sftp::SftpBackend;

/// Tạo backend dùng cho ứng dụng.
///
/// BACKEND-HOOK(factory): ĐIỂM THAY THẾ DUY NHẤT giữa lõi giả lập và lõi thật. Model, Store và UI
/// không phải sửa.
pub fn create(sink: EventSink) -> Arc<dyn Backend> {
    Arc::new(SftpBackend::new(sink))
}

/// Trạng thái khởi đầu của ứng dụng từ DỮ LIỆU THẬT: IP LAN của máy, tài khoản / cổng / thư mục
/// chia sẻ đã lưu ở lần chạy trước, và đường dẫn file log trong `data/`.
///
/// BACKEND-HOOK(initial-data): thay cho `model::mock::initial_state()`.
pub fn initial_state() -> AppState {
    let boot = bootstrap::bootstrap();
    AppState::with_saved(
        boot.host,
        boot.shared_folder.clone(),
        boot.log_path.clone(),
        boot.credentials.clone(),
        boot.port,
    )
}
