//! Khối 3 — Thư mục chia sẻ: đường dẫn đang chọn, hộp thoại chọn thư mục và kéo-thả.

use std::path::PathBuf;

use super::bridge::BackendCommand;
use super::effect::{Effect, Effects};
use super::state::AppState;
use super::toast::ToastKind;

/// Một mục được thả vào cửa sổ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedPath {
    pub path: PathBuf,
    pub is_dir: bool,
}

impl DroppedPath {
    /// Phân loại đường dẫn (thư mục hay tệp) bằng metadata của hệ thống tệp.
    ///
    /// Gọi ở "biên" của UI (trong trình xử lý thả) để reducer luôn thuần và test được.
    pub fn probe(path: PathBuf) -> Self {
        let is_dir = path.is_dir();
        Self { path, is_dir }
    }
}

#[derive(Debug, Clone)]
pub struct ShareState {
    /// Thư mục đang được chọn để chia sẻ.
    pub folder: PathBuf,
    /// Hộp thoại chọn thư mục đang mở (chặn mở chồng nhiều hộp thoại).
    pub dialog_open: bool,
}

impl ShareState {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            dialog_open: false,
        }
    }

    /// Đường dẫn đầy đủ để hiển thị.
    pub fn display_path(&self) -> String {
        self.folder.display().to_string()
    }

    /// Tên thư mục (thành phần cuối); với thư mục gốc thì trả về cả đường dẫn.
    pub fn folder_name(&self) -> String {
        match self.folder.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            None => self.display_path(),
        }
    }
}

impl AppState {
    pub(super) fn on_pick_folder(&mut self, fx: &mut Effects) {
        if self.share.dialog_open {
            return;
        }
        self.share.dialog_open = true;
        fx.push(Effect::OpenFolderDialog);
    }

    pub(super) fn on_folder_picked(&mut self, picked: Option<PathBuf>, fx: &mut Effects) {
        self.share.dialog_open = false;
        // `None` = người dùng huỷ hộp thoại: không làm gì thêm.
        if let Some(path) = picked {
            self.apply_shared_folder(path, fx);
        }
    }

    pub(super) fn on_paths_dropped(&mut self, items: Vec<DroppedPath>, fx: &mut Effects) {
        if items.is_empty() {
            return;
        }
        let first_dir = items.iter().find(|item| item.is_dir).map(|item| item.path.clone());
        match first_dir {
            None => {
                self.notify(
                    fx,
                    ToastKind::Error,
                    "Chỉ chia sẻ được thư mục. Hãy thả một thư mục thay vì tệp",
                );
            }
            Some(path) => {
                self.apply_shared_folder(path, fx);
                if items.len() > 1 {
                    self.notify(
                        fx,
                        ToastKind::Info,
                        "Chỉ chia sẻ được một thư mục. Đã chọn thư mục đầu tiên",
                    );
                }
            }
        }
    }

    fn apply_shared_folder(&mut self, path: PathBuf, fx: &mut Effects) {
        if self.share.folder == path {
            self.notify(fx, ToastKind::Info, "Thư mục này đang được chia sẻ");
            return;
        }
        self.share.folder = path.clone();
        // BACKEND-HOOK(update-shared-folder): báo cho lõi SFTP thư mục chia sẻ mới.
        fx.push(Effect::Backend(BackendCommand::UpdateSharedFolder(path)));

        let name = self.share.folder_name();
        let message = if self.server.status.is_running() {
            format!("Đã đổi thư mục chia sẻ sang “{name}”. Áp dụng cho các kết nối mới")
        } else {
            format!("Đã chọn thư mục “{name}”")
        };
        self.notify(fx, ToastKind::Success, message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_classifies_directories_and_missing_paths() {
        let dir = DroppedPath::probe(std::env::temp_dir());
        assert!(dir.is_dir);

        let missing = DroppedPath::probe(std::env::temp_dir().join("peashare-khong-ton-tai-xyz"));
        assert!(!missing.is_dir);
    }

    #[test]
    fn folder_name_is_last_component_or_whole_path_for_roots() {
        let docs = ShareState::new(PathBuf::from("/share/docs"));
        assert_eq!(docs.folder_name(), "docs");

        let root = ShareState::new(PathBuf::from("/"));
        assert_eq!(root.folder_name(), "/");
    }
}
