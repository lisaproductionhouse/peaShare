//! Trạng thái gốc của ứng dụng và bộ cập nhật (`reduce`).
//!
//! `AppState` gom bốn khối giao diện + hàng đợi toast. Cách duy nhất để thay đổi nó là
//! `reduce(action)`; hàm này không có tác dụng phụ — mọi việc "bên ngoài" (clipboard, hộp
//! thoại, backend, hẹn giờ) được trả về dưới dạng `Vec<Effect>` cho Store thực thi.
//!
//! Phần xử lý từng Action nằm cạnh dữ liệu của khối tương ứng (`server.rs`, `account.rs`,
//! `share.rs`, `connections.rs`, `toast.rs`); file này chỉ điều phối.

use std::net::Ipv4Addr;
use std::path::PathBuf;

use super::account::{AccountState, Credentials, DEFAULT_PASSWORD, DEFAULT_USERNAME};
use super::action::Action;
use super::bridge::BackendEvent;
use super::connections::ConnectionsState;
use super::effect::Effects;
use super::server::{ServerState, DEFAULT_PORT};
use super::share::ShareState;
use super::toast::Toasts;

#[derive(Debug, Clone)]
pub struct AppState {
    /// Khối 1: trạng thái server, địa chỉ kết nối, cổng.
    pub server: ServerState,
    /// Khối 2: tài khoản đăng nhập.
    pub account: AccountState,
    /// Khối 3: thư mục chia sẻ.
    pub share: ShareState,
    /// Khối 4: thiết bị đang kết nối và file log.
    pub connections: ConnectionsState,
    /// Thông báo ngắn đang hiển thị.
    pub toasts: Toasts,
}

impl AppState {
    /// Trạng thái khởi đầu theo đặc tả: server dừng, cổng 2222, tài khoản `user` / `88888888`,
    /// chưa có thiết bị nào kết nối.
    pub fn new(host: Ipv4Addr, shared_folder: PathBuf, log_path: PathBuf) -> Self {
        let defaults = Credentials {
            username: DEFAULT_USERNAME.to_string(),
            password: DEFAULT_PASSWORD.to_string(),
        };
        Self {
            server: ServerState::new(host, DEFAULT_PORT),
            account: AccountState::new(defaults),
            share: ShareState::new(shared_folder),
            connections: ConnectionsState::new(log_path),
            toasts: Toasts::default(),
        }
    }

    /// Trạng thái khởi đầu từ dữ liệu **đã lưu** ở lần chạy trước (tài khoản, cổng, thư mục
    /// chia sẻ). Lõi SFTP thật dùng hàm này thay cho [`AppState::new`] để không bắt đầu từ dữ liệu
    /// giả lập; phần còn lại giống hệt `new`.
    pub fn with_saved(
        host: Ipv4Addr,
        shared_folder: PathBuf,
        log_path: PathBuf,
        credentials: Credentials,
        port: u16,
    ) -> Self {
        let mut state = Self::new(host, shared_folder, log_path);
        state.account = AccountState::new(credentials);
        state.server = ServerState::new(host, port);
        state
    }

    /// Áp dụng một Action vào state và trả về các việc bên ngoài cần làm.
    pub fn reduce(&mut self, action: Action) -> Effects {
        let mut fx = Effects::new();
        match action {
            // ── Khối 1: server và địa chỉ kết nối
            Action::ToggleServer => self.on_toggle_server(&mut fx),
            Action::StartServer => self.on_start_server(&mut fx),
            Action::CopyServerUrl => self.on_copy_server_url(&mut fx),
            Action::EditPort(text) => self.on_edit_port(text, &mut fx),
            Action::CommitPort => self.on_commit_port(&mut fx),
            Action::StepPort(delta) => self.on_step_port(delta, &mut fx),

            // ── Khối 2: tài khoản đăng nhập
            Action::EditUsername(text) => self.on_edit_username(text),
            Action::EditPassword(text) => self.on_edit_password(text),
            Action::TogglePasswordVisibility => self.on_toggle_password_visibility(),
            Action::GeneratePassword => self.on_generate_password(&mut fx),
            Action::SaveAccount => self.on_save_account(&mut fx),
            Action::CopyUsername => self.on_copy_username(&mut fx),
            Action::CopyPassword => self.on_copy_password(&mut fx),

            // ── Khối 3: thư mục chia sẻ
            Action::PickFolder => self.on_pick_folder(&mut fx),
            Action::PathsDropped(items) => self.on_paths_dropped(items, &mut fx),

            // ── Khối 4: kết nối và nhật ký
            Action::CopyLogPath => self.on_copy_log_path(&mut fx),

            // ── Hệ thống
            Action::DismissToast(id) => self.toasts.dismiss(id),

            // ── Kết quả quay về từ Effect
            Action::PasswordGenerated(password) => self.on_password_generated(password, &mut fx),
            Action::FolderPicked(picked) => self.on_folder_picked(picked, &mut fx),

            // ── Sự kiện từ lõi SFTP (BACKEND-HOOK(backend-event))
            Action::Backend(event) => match event {
                BackendEvent::ServerStarted => self.on_server_started(),
                BackendEvent::ServerStartFailed(reason) => {
                    self.on_server_start_failed(reason, &mut fx)
                }
                BackendEvent::ServerStopped { reason } => {
                    self.on_server_stopped(reason, &mut fx)
                }
                BackendEvent::DeviceConnected(device) => self.on_device_connected(device),
                BackendEvent::DeviceDisconnected(id) => self.on_device_disconnected(id),
                BackendEvent::DeviceActivity { id, activity } => {
                    self.on_device_activity(id, activity)
                }
                BackendEvent::HostChanged(host) => self.on_host_changed(host),
                BackendEvent::Notice { kind, message } => self.notify(&mut fx, kind, message),
            },
        }
        fx
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::model::account::{UsernameError, GENERATED_PASSWORD_LEN};
    use crate::model::bridge::BackendCommand;
    use crate::model::connections::{ConnectedDevice, DeviceId, DeviceKind};
    use crate::model::effect::Effect;
    use crate::model::server::{PortError, ServerStatus};
    use crate::model::share::DroppedPath;
    use crate::model::toast::ToastKind;

    // ── Tiện ích dùng chung ─────────────────────────────────────────────────────

    fn fresh() -> AppState {
        AppState::new(
            Ipv4Addr::new(192, 168, 2, 195),
            PathBuf::from("/share/docs"),
            PathBuf::from("/app/connection_log.txt"),
        )
    }

    /// Bật server và giả lập backend báo đã chạy.
    fn run_server(state: &mut AppState) {
        state.reduce(Action::ToggleServer);
        state.reduce(Action::Backend(BackendEvent::ServerStarted));
        assert_eq!(state.server.status, ServerStatus::Running);
    }

    fn device(id: u64) -> ConnectedDevice {
        ConnectedDevice {
            id: DeviceId(id),
            name: format!("thiet-bi-{id}"),
            ip: Ipv4Addr::new(192, 168, 2, 100),
            kind: DeviceKind::Phone,
            connected_at: Instant::now(),
        }
    }

    fn backend_commands(fx: &Effects) -> Vec<&BackendCommand> {
        fx.iter()
            .filter_map(|effect| match effect {
                Effect::Backend(command) => Some(command),
                _ => None,
            })
            .collect()
    }

    fn toast_kinds(state: &AppState) -> Vec<ToastKind> {
        state.toasts.as_slice().iter().map(|toast| toast.kind).collect()
    }

    // ── Khối 1: server ──────────────────────────────────────────────────────────

    #[test]
    fn defaults_match_spec() {
        let s = fresh();
        assert_eq!(s.server.status, ServerStatus::Stopped);
        assert_eq!(s.server.url(), "sftp://192.168.2.195:2222");
        assert_eq!(s.account.saved.username, "user");
        assert_eq!(s.account.saved.password, "88888888");
        assert!(!s.account.password_visible);
        assert_eq!(s.connections.count(), 0);
        assert_eq!(s.connections.count_label(), "0 thiết bị");
        assert!(s.connections.log_path.ends_with("connection_log.txt"));
        assert!(s.toasts.is_empty());
    }

    #[test]
    fn start_and_stop_flow() {
        let mut s = fresh();

        let fx = s.reduce(Action::ToggleServer);
        assert_eq!(s.server.status, ServerStatus::Starting);
        assert!(matches!(
            backend_commands(&fx).as_slice(),
            [BackendCommand::StartServer(config)]
                if config.port == 2222
                    && config.credentials.username == "user"
                    && config.shared_folder == PathBuf::from("/share/docs")
        ));

        s.reduce(Action::Backend(BackendEvent::ServerStarted));
        assert_eq!(s.server.status, ServerStatus::Running);

        let fx = s.reduce(Action::ToggleServer);
        assert_eq!(s.server.status, ServerStatus::Stopping);
        assert!(matches!(
            backend_commands(&fx).as_slice(),
            [BackendCommand::StopServer]
        ));

        s.reduce(Action::Backend(BackendEvent::ServerStopped { reason: None }));
        assert_eq!(s.server.status, ServerStatus::Stopped);
        assert!(s.toasts.is_empty(), "dừng theo yêu cầu không cần báo lỗi");
    }

    #[test]
    fn start_uses_saved_account_not_unsaved_drafts() {
        let mut s = fresh();
        s.reduce(Action::EditUsername("alice".into()));
        let fx = s.reduce(Action::ToggleServer);
        assert!(matches!(
            backend_commands(&fx).as_slice(),
            [BackendCommand::StartServer(config)] if config.credentials.username == "user"
        ));
    }

    #[test]
    fn toggle_is_ignored_while_transitioning() {
        let mut s = fresh();
        s.reduce(Action::ToggleServer);
        let fx = s.reduce(Action::ToggleServer);
        assert!(fx.is_empty());
        assert_eq!(s.server.status, ServerStatus::Starting);
    }

    #[test]
    fn start_failure_returns_to_stopped_with_error_toast() {
        let mut s = fresh();
        s.reduce(Action::ToggleServer);
        s.reduce(Action::Backend(BackendEvent::ServerStartFailed(
            "Cổng 2222 đang được sử dụng".into(),
        )));
        assert_eq!(s.server.status, ServerStatus::Stopped);
        assert_eq!(toast_kinds(&s), vec![ToastKind::Error]);
    }

    #[test]
    fn unexpected_stop_reports_error() {
        let mut s = fresh();
        run_server(&mut s);
        s.reduce(Action::Backend(BackendEvent::ServerStopped {
            reason: Some("mất kết nối mạng".into()),
        }));
        assert_eq!(s.server.status, ServerStatus::Stopped);
        assert_eq!(toast_kinds(&s), vec![ToastKind::Error]);
    }

    #[test]
    fn port_editing_keeps_last_valid_port_and_commit_reverts() {
        let mut s = fresh();

        s.reduce(Action::EditPort("3333".into()));
        assert_eq!(s.server.port, 3333);
        assert_eq!(s.server.url(), "sftp://192.168.2.195:3333");
        assert_eq!(s.server.port_error(), None);

        s.reduce(Action::EditPort("abc".into()));
        assert_eq!(s.server.port, 3333, "giữ cổng hợp lệ gần nhất");
        assert_eq!(s.server.port_error(), Some(PortError::NotANumber));

        s.reduce(Action::EditPort("80".into()));
        assert_eq!(s.server.port_error(), Some(PortError::OutOfRange));
        s.reduce(Action::EditPort("99999".into()));
        assert_eq!(s.server.port_error(), Some(PortError::OutOfRange));
        s.reduce(Action::EditPort("".into()));
        assert_eq!(s.server.port_error(), Some(PortError::Empty));

        let rev_before = s.server.port_rev;
        s.reduce(Action::CommitPort);
        assert_eq!(s.server.port_input, "3333", "hoàn tác về cổng hợp lệ");
        assert_eq!(s.server.port_error(), None);
        assert_ne!(s.server.port_rev, rev_before, "UI phải đẩy lại text vào ô nhập");
        assert_eq!(toast_kinds(&s), vec![ToastKind::Warning], "hoàn tác phải báo lý do");
    }

    #[test]
    fn invalid_commit_explains_what_is_valid_and_where_it_went_back_to() {
        let mut s = fresh();
        s.reduce(Action::EditPort("80".into()));
        s.reduce(Action::CommitPort);
        let message = &s.toasts.as_slice()[0].message;
        assert!(message.contains("1024"), "nêu dải hợp lệ: {message}");
        assert!(message.contains("2222"), "nêu cổng đã quay về: {message}");

        // Nhấn Enter rồi rời ô (hai lần commit liên tiếp) không được báo lặp.
        s.reduce(Action::CommitPort);
        assert_eq!(s.toasts.len(), 1);
    }

    #[test]
    fn commit_port_normalizes_valid_input() {
        let mut s = fresh();
        s.reduce(Action::EditPort(" 02222 ".into()));
        assert_eq!(s.server.port, 2222);
        s.reduce(Action::CommitPort);
        assert_eq!(s.server.port_input, "2222");
        assert!(s.toasts.is_empty(), "nhập hợp lệ thì chỉ chuẩn hoá, không báo gì");
    }

    #[test]
    fn port_is_locked_while_server_is_not_stopped() {
        let mut s = fresh();
        run_server(&mut s);

        s.reduce(Action::EditPort("4444".into()));
        assert_eq!(s.server.port, 2222);
        assert_eq!(s.server.port_input, "2222");

        s.reduce(Action::StepPort(5));
        assert_eq!(s.server.port, 2222);
    }

    #[test]
    fn step_port_clamps_to_valid_range() {
        let mut s = fresh();
        s.reduce(Action::StepPort(1));
        assert_eq!(s.server.port, 2223);
        assert_eq!(s.server.port_input, "2223");

        s.reduce(Action::StepPort(-100_000));
        assert_eq!(s.server.port, 1024);

        s.reduce(Action::StepPort(100_000));
        assert_eq!(s.server.port, 65535);
    }

    #[test]
    fn invalid_port_blocks_start() {
        let mut s = fresh();
        s.reduce(Action::EditPort("x".into()));
        let fx = s.reduce(Action::ToggleServer);
        assert_eq!(s.server.status, ServerStatus::Stopped);
        assert!(backend_commands(&fx).is_empty());
        assert_eq!(toast_kinds(&s), vec![ToastKind::Error]);
    }

    #[test]
    fn copy_server_url_warns_when_server_is_stopped() {
        let mut s = fresh();
        let fx = s.reduce(Action::CopyServerUrl);
        assert!(fx.contains(&Effect::CopyToClipboard("sftp://192.168.2.195:2222".to_string())));
        assert_eq!(toast_kinds(&s), vec![ToastKind::Warning]);

        run_server(&mut s);
        s.reduce(Action::CopyServerUrl);
        assert_eq!(toast_kinds(&s).last(), Some(&ToastKind::Success));
    }

    // ── Khối 2: tài khoản ───────────────────────────────────────────────────────

    #[test]
    fn account_save_flow() {
        let mut s = fresh();
        s.reduce(Action::EditUsername("alice".into()));
        s.reduce(Action::EditPassword("secret123".into()));
        assert!(s.account.is_dirty());
        assert!(s.account.can_save());

        let fx = s.reduce(Action::SaveAccount);
        assert_eq!(s.account.saved.username, "alice");
        assert_eq!(s.account.saved.password, "secret123");
        assert!(!s.account.is_dirty());
        assert!(matches!(
            backend_commands(&fx).as_slice(),
            [BackendCommand::UpdateCredentials(credentials)] if credentials.username == "alice"
        ));
        assert_eq!(toast_kinds(&s), vec![ToastKind::Success]);
    }

    #[test]
    fn save_without_changes_is_a_noop() {
        let mut s = fresh();
        assert!(!s.account.can_save());
        let fx = s.reduce(Action::SaveAccount);
        assert!(backend_commands(&fx).is_empty());
        assert_eq!(toast_kinds(&s), vec![ToastKind::Info]);
    }

    #[test]
    fn invalid_account_blocks_save() {
        let mut s = fresh();
        s.reduce(Action::EditUsername("bad name".into()));
        assert_eq!(s.account.username_error(), Some(UsernameError::InvalidChar));
        assert!(!s.account.can_save());

        let fx = s.reduce(Action::SaveAccount);
        assert_eq!(s.account.saved.username, "user");
        assert!(backend_commands(&fx).is_empty());
        assert_eq!(toast_kinds(&s), vec![ToastKind::Error]);
    }

    #[test]
    fn generate_password_round_trip() {
        let mut s = fresh();
        let fx = s.reduce(Action::GeneratePassword);
        assert_eq!(
            fx,
            vec![Effect::GeneratePassword {
                length: GENERATED_PASSWORD_LEN
            }]
        );

        let rev_before = s.account.password_rev;
        s.reduce(Action::PasswordGenerated("Abcdef234567".into()));
        assert_eq!(s.account.password_input, "Abcdef234567");
        assert!(s.account.password_visible, "hiện mật khẩu vừa tạo");
        assert_ne!(s.account.password_rev, rev_before);
        assert!(s.account.is_dirty());
        assert_eq!(s.account.saved.password, "88888888", "chưa lưu thì chưa áp dụng");
    }

    #[test]
    fn toggle_password_visibility_flips() {
        let mut s = fresh();
        s.reduce(Action::TogglePasswordVisibility);
        assert!(s.account.password_visible);
        s.reduce(Action::TogglePasswordVisibility);
        assert!(!s.account.password_visible);
    }

    #[test]
    fn copy_credentials_warns_only_for_unsaved_field() {
        let mut s = fresh();

        let fx = s.reduce(Action::CopyUsername);
        assert!(fx.contains(&Effect::CopyToClipboard("user".into())));
        let fx = s.reduce(Action::CopyPassword);
        assert!(fx.contains(&Effect::CopyToClipboard("88888888".into())));
        assert_eq!(toast_kinds(&s), vec![ToastKind::Success, ToastKind::Success]);

        s.reduce(Action::EditPassword("changed-pass".into()));
        s.reduce(Action::CopyUsername);
        assert_eq!(toast_kinds(&s).last(), Some(&ToastKind::Success));
        s.reduce(Action::CopyPassword);
        assert_eq!(toast_kinds(&s).last(), Some(&ToastKind::Warning));
    }

    // ── Khối 3: thư mục chia sẻ ─────────────────────────────────────────────────

    #[test]
    fn pick_folder_flow() {
        let mut s = fresh();

        let fx = s.reduce(Action::PickFolder);
        assert_eq!(fx, vec![Effect::OpenFolderDialog]);
        assert!(s.share.dialog_open);
        assert!(
            s.reduce(Action::PickFolder).is_empty(),
            "không mở hai hộp thoại cùng lúc"
        );

        let fx = s.reduce(Action::FolderPicked(Some(PathBuf::from("/data/photos"))));
        assert!(!s.share.dialog_open);
        assert_eq!(s.share.folder, PathBuf::from("/data/photos"));
        assert!(matches!(
            backend_commands(&fx).as_slice(),
            [BackendCommand::UpdateSharedFolder(path)] if path == &PathBuf::from("/data/photos")
        ));

        // Huỷ hộp thoại: không đổi gì.
        s.reduce(Action::PickFolder);
        let fx = s.reduce(Action::FolderPicked(None));
        assert!(!s.share.dialog_open);
        assert_eq!(s.share.folder, PathBuf::from("/data/photos"));
        assert!(backend_commands(&fx).is_empty());
    }

    #[test]
    fn picking_the_same_folder_only_informs() {
        let mut s = fresh();
        let fx = s.reduce(Action::FolderPicked(Some(PathBuf::from("/share/docs"))));
        assert!(backend_commands(&fx).is_empty());
        assert_eq!(toast_kinds(&s), vec![ToastKind::Info]);
    }

    #[test]
    fn drop_handling() {
        let mut s = fresh();

        // Chỉ thả tệp → báo lỗi, giữ nguyên thư mục.
        s.reduce(Action::PathsDropped(vec![DroppedPath {
            path: PathBuf::from("/tmp/a.txt"),
            is_dir: false,
        }]));
        assert_eq!(s.share.folder, PathBuf::from("/share/docs"));
        assert_eq!(toast_kinds(&s), vec![ToastKind::Error]);

        // Thả một tệp và một thư mục → chọn thư mục, kèm lưu ý chỉ chọn được một.
        s.reduce(Action::PathsDropped(vec![
            DroppedPath {
                path: PathBuf::from("/tmp/b.txt"),
                is_dir: false,
            },
            DroppedPath {
                path: PathBuf::from("/tmp/photos"),
                is_dir: true,
            },
        ]));
        assert_eq!(s.share.folder, PathBuf::from("/tmp/photos"));
        assert_eq!(
            toast_kinds(&s),
            vec![ToastKind::Error, ToastKind::Success, ToastKind::Info]
        );
    }

    // ── Khối 4: thiết bị và log ─────────────────────────────────────────────────

    #[test]
    fn devices_follow_server_events() {
        let mut s = fresh();

        // Server đang tắt → bỏ qua sự kiện thiết bị đến muộn.
        s.reduce(Action::Backend(BackendEvent::DeviceConnected(device(1))));
        assert_eq!(s.connections.count(), 0);

        run_server(&mut s);
        s.reduce(Action::Backend(BackendEvent::DeviceConnected(device(1))));
        s.reduce(Action::Backend(BackendEvent::DeviceConnected(device(2))));
        s.reduce(Action::Backend(BackendEvent::DeviceConnected(device(2)))); // trùng id
        assert_eq!(s.connections.count(), 2);
        assert_eq!(s.connections.devices[0].id, DeviceId(2), "mới nhất ở đầu");
        assert_eq!(s.connections.count_label(), "2 thiết bị");

        s.reduce(Action::Backend(BackendEvent::DeviceDisconnected(DeviceId(1))));
        assert_eq!(s.connections.count(), 1);

        s.reduce(Action::ToggleServer);
        s.reduce(Action::Backend(BackendEvent::ServerStopped { reason: None }));
        assert_eq!(s.connections.count(), 0, "tắt server thì xoá danh sách");
    }

    #[test]
    fn copy_log_path() {
        let mut s = fresh();
        let fx = s.reduce(Action::CopyLogPath);
        let expected = PathBuf::from("/app/connection_log.txt").display().to_string();
        assert!(fx.contains(&Effect::CopyToClipboard(expected)));
        assert_eq!(toast_kinds(&s), vec![ToastKind::Success]);
    }

    // ── Toast ───────────────────────────────────────────────────────────────────

    #[test]
    fn toasts_are_capped_and_expire() {
        let mut s = fresh();
        let mut ids = Vec::new();
        for _ in 0..4 {
            let fx = s.reduce(Action::CopyLogPath);
            // Mỗi toast đi kèm một hẹn giờ tự đóng.
            let id = fx.iter().find_map(|effect| match effect {
                Effect::Delay {
                    action: Action::DismissToast(id),
                    ..
                } => Some(*id),
                _ => None,
            });
            ids.push(id.expect("mỗi toast phải có hẹn giờ tự đóng"));
        }
        assert_eq!(s.toasts.len(), 3, "tối đa 3 toast cùng lúc");

        s.reduce(Action::DismissToast(ids[3]));
        assert_eq!(s.toasts.len(), 2);

        // Toast đầu đã bị đẩy ra từ trước: hẹn giờ đến muộn không được làm gì.
        s.reduce(Action::DismissToast(ids[0]));
        assert_eq!(s.toasts.len(), 2);
    }
    // ── Dữ liệu đã lưu, cổng, thông báo từ lõi ──────────────────────────────────

    #[test]
    fn with_saved_restores_account_and_port() {
        let saved = Credentials {
            username: "alice".to_string(),
            password: "mat-khau-dai".to_string(),
        };
        let s = AppState::with_saved(
            Ipv4Addr::new(10, 0, 0, 5),
            PathBuf::from("/share/saved"),
            PathBuf::from("/app/data/connection_log.txt"),
            saved.clone(),
            8022,
        );
        assert_eq!(s.account.saved, saved);
        assert_eq!(s.account.username_input, "alice");
        assert_eq!(s.server.port, 8022);
        assert_eq!(s.server.port_input, "8022");
        assert_eq!(s.server.url(), "sftp://10.0.0.5:8022");
        assert_eq!(s.share.folder, PathBuf::from("/share/saved"));
        assert_eq!(s.server.status, ServerStatus::Stopped);
    }

    #[test]
    fn valid_port_changes_are_persisted_through_the_backend() {
        let mut s = fresh();

        // Gõ một cổng hợp lệ mới → lưu.
        let fx = s.reduce(Action::EditPort("8022".to_string()));
        assert_eq!(
            backend_commands(&fx),
            vec![&BackendCommand::UpdatePort(8022)]
        );

        // Gõ dở (chưa hợp lệ) hoặc gõ lại đúng số cũ → không lưu.
        assert!(backend_commands(&s.reduce(Action::EditPort("80".to_string()))).is_empty());
        assert!(backend_commands(&s.reduce(Action::EditPort("8022".to_string()))).is_empty());

        // Bấm tăng/giảm → lưu giá trị mới; chạm trần thì không còn gì để lưu.
        let fx = s.reduce(Action::StepPort(1));
        assert_eq!(
            backend_commands(&fx),
            vec![&BackendCommand::UpdatePort(8023)]
        );
        s.reduce(Action::StepPort(i32::MAX));
        assert_eq!(s.server.port, u16::MAX);
        assert!(backend_commands(&s.reduce(Action::StepPort(1))).is_empty());
    }

    #[test]
    fn port_is_not_persisted_while_it_is_locked() {
        let mut s = fresh();
        s.reduce(Action::ToggleServer); // Starting → khoá ô cổng
        assert!(backend_commands(&s.reduce(Action::EditPort("9000".to_string()))).is_empty());
        assert!(backend_commands(&s.reduce(Action::StepPort(1))).is_empty());
        assert_eq!(s.server.port, DEFAULT_PORT);
    }

    #[test]
    fn backend_notice_becomes_a_toast() {
        let mut s = fresh();
        s.reduce(Action::Backend(BackendEvent::Notice {
            kind: ToastKind::Error,
            message: "Không ghi được thư mục dữ liệu".to_string(),
        }));
        assert_eq!(toast_kinds(&s), vec![ToastKind::Error]);
    }

    #[test]
    fn host_change_updates_the_displayed_address() {
        let mut s = fresh();
        s.reduce(Action::Backend(BackendEvent::HostChanged(Ipv4Addr::new(
            172, 16, 0, 9,
        ))));
        assert_eq!(s.server.host, Ipv4Addr::new(172, 16, 0, 9));
        assert_eq!(s.server.url(), "sftp://172.16.0.9:2222");
    }
    // ── Tự bật server khi mở app ────────────────────────────────────────────────

    #[test]
    fn start_server_action_only_starts_a_stopped_server() {
        let mut s = fresh();
        let fx = s.reduce(Action::StartServer);
        assert_eq!(s.server.status, ServerStatus::Starting);
        let commands = backend_commands(&fx);
        assert_eq!(commands.len(), 1);
        assert!(matches!(commands[0], BackendCommand::StartServer(_)));

        // Đang khởi động: không gửi lệnh thứ hai.
        assert!(backend_commands(&s.reduce(Action::StartServer)).is_empty());

        // Đang chạy: tuyệt đối không tắt (khác với ToggleServer).
        s.reduce(Action::Backend(BackendEvent::ServerStarted));
        assert_eq!(s.server.status, ServerStatus::Running);
        assert!(backend_commands(&s.reduce(Action::StartServer)).is_empty());
        assert_eq!(s.server.status, ServerStatus::Running);
    }

    #[test]
    fn auto_start_at_launch_uses_the_restored_settings() {
        let saved = Credentials {
            username: "alice".to_string(),
            password: "mat-khau-dai".to_string(),
        };
        let mut s = AppState::with_saved(
            Ipv4Addr::new(10, 0, 0, 5),
            PathBuf::from("/share/saved"),
            PathBuf::from("/app/data/connection_log.txt"),
            saved.clone(),
            8022,
        );
        let fx = s.reduce(Action::StartServer);
        let commands = backend_commands(&fx);
        let BackendCommand::StartServer(config) = commands[0] else {
            panic!("phải gửi lệnh bật server: {commands:?}");
        };
        assert_eq!(config.port, 8022);
        assert_eq!(config.credentials, saved);
        assert_eq!(config.shared_folder, PathBuf::from("/share/saved"));
    }

    #[test]
    fn failed_auto_start_leaves_a_stopped_server_the_user_can_retry() {
        let mut s = fresh();
        s.reduce(Action::StartServer);
        s.reduce(Action::Backend(BackendEvent::ServerStartFailed(
            "Cổng 2222 đang được ứng dụng khác sử dụng.".to_string(),
        )));
        assert_eq!(s.server.status, ServerStatus::Stopped);
        assert_eq!(toast_kinds(&s), vec![ToastKind::Error]);

        // Người dùng sửa xong thì bật lại bằng nút như bình thường.
        let fx = s.reduce(Action::ToggleServer);
        assert_eq!(s.server.status, ServerStatus::Starting);
        assert_eq!(backend_commands(&fx).len(), 1);
    }
}
