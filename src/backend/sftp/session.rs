//! Một phiên SSH: xác thực bằng mật khẩu, mở kênh `sftp` (qua subsystem hoặc qua `exec`) và
//! ghi nhận thiết bị vào danh sách phiên. Mã chuyển nguyên từ bản EGUI (`server.rs`).

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::SystemTime;

use russh::server::{Auth, Msg, Session};
use russh::{Channel, ChannelId, MethodKind, MethodSet};

use super::clients::{self, ClientInfo, ConnectedClients, SharedCredentials, SharedRoot};
use super::handler::SftpHandler;

/// Nhà máy tạo phiên: mỗi kết nối TCP mới nhận một `SshSession` riêng.
#[derive(Clone)]
pub(super) struct SshServer {
    pub(super) root: SharedRoot,
    pub(super) credentials: SharedCredentials,
    pub(super) clients: ConnectedClients,
    pub(super) next_client_id: Arc<AtomicU64>,
}

impl SshServer {
    pub(super) fn new_session(&self, peer_addr: Option<SocketAddr>) -> SshSession {
        log::info!(target: "app", ">>> Co ket noi TCP moi den tu: {:?}", peer_addr);
        clients::prune_disconnected(&self.clients);
        SshSession {
            root: self.root.clone(),
            credentials: self.credentials.clone(),
            clients: self.clients.clone(),
            next_client_id: self.next_client_id.clone(),
            channel: None,
            peer: peer_addr,
            client_id: None,
        }
    }
}

pub(super) struct SshSession {
    root: SharedRoot,
    credentials: SharedCredentials,
    clients: ConnectedClients,
    next_client_id: Arc<AtomicU64>,
    channel: Option<Channel<Msg>>,
    peer: Option<std::net::SocketAddr>,
    /// Đặt sau khi đăng nhập thành công — dùng để gỡ khỏi danh sách "đang kết nối" khi
    /// phiên kết thúc (xem `Drop` bên dưới).
    client_id: Option<u64>,
}

impl Drop for SshSession {
    fn drop(&mut self) {
        if let Some(id) = self.client_id {
            if let Ok(mut list) = self.clients.lock() {
                if let Some(c) = list.iter_mut().find(|c| c.id == id) {
                    c.disconnected_at = Some(SystemTime::now());
                    c.active_transfers.clear(); // phiên đã đóng, không còn gì "đang truyền" nữa
                                                // Thiết bị đã ngắt hẳn -> chắc chắn không còn file nào tới nữa, chốt
                                                // ngay tổng kết đang treo thay vì phải chờ tác vụ quét định kỳ.
                    if let Some(batch) = c.pending_batch.take() {
                        c.last_completed = Some(batch.into_summary());
                    }
                }
            }
            log::info!(target: "app", "[{:?}] Thiet bi ngat ket noi", self.peer);
        }
    }
}

impl russh::server::Handler for SshSession {
    type Error = anyhow::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        let ok = self
            .credentials
            .read()
            .map(|c| user == c.username && password == c.password)
            .unwrap_or(false);
        log::info!(
            target: "app",
            "[{:?}] auth_password: user='{}' -> {}",
            self.peer,
            user,
            if ok { "CHAP NHAN" } else { "TU CHOI (sai username/password)" }
        );
        if ok {
            let id = self.next_client_id.fetch_add(1, Ordering::Relaxed);
            self.client_id = Some(id);
            if let Ok(mut list) = self.clients.lock() {
                list.push(ClientInfo {
                    id,
                    addr: self
                        .peer
                        .map(|p| p.to_string())
                        .unwrap_or_else(|| "?".to_string()),
                    connected_at: SystemTime::now(),
                    disconnected_at: None,
                    active_transfers: Vec::new(),
                    files_completed: 0,
                    batch_total_hint: None,
                    batch_completed: 0,
                    last_completed: None,
                    pending_batch: None,
                });
            }
            Ok(Auth::Accept)
        } else {
            Ok(Auth::reject())
        }
    }

    // QUAN TRỌNG: mặc định của russh cho phương thức này là `Auth::Accept` — tức "vâng,
    // publickey của bạn dùng được" — rồi sau đó mới thực sự từ chối ở bước ký xác nhận
    // (`auth_publickey`, mặc định `reject`). Kiểu "ừ được... à không được" đó khiến một
    // số client SFTP (đặc biệt trên di động) hiểu nhầm là lỗi bất thường và ngừng thử
    // tiếp thay vì rơi xuống dùng mật khẩu. Vì server này chỉ dùng mật khẩu, TỪ CHỐI
    // NGAY ở bước này và gợi ý rõ "hãy dùng password" để client biết rơi xuống ngay.
    async fn auth_publickey_offered(
        &mut self,
        user: &str,
        _public_key: &russh::keys::ssh_key::PublicKey,
    ) -> Result<Auth, Self::Error> {
        log::info!(target: "app", "[{:?}] auth_publickey_offered: user='{}' -> tu choi, chi cho phep password", self.peer, user);
        Ok(password_only_rejection())
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        _public_key: &russh::keys::ssh_key::PublicKey,
    ) -> Result<Auth, Self::Error> {
        log::info!(target: "app", "[{:?}] auth_publickey (da ky): user='{}' -> tu choi, chi cho phep password", self.peer, user);
        Ok(password_only_rejection())
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        user: &str,
        _submethods: &str,
        _response: Option<russh::server::Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        log::info!(target: "app", "[{:?}] auth_keyboard_interactive: user='{}' -> tu choi, chi cho phep password", self.peer, user);
        Ok(password_only_rejection())
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        _session: &mut Session,
    ) -> Result<bool, Self::Error> {
        log::info!(target: "app", "[{:?}] Mo channel session (sau khi da dang nhap thanh cong)", self.peer);
        self.channel = Some(channel);
        Ok(true)
    }

    async fn channel_eof(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.close(channel)?;
        Ok(())
    }

    // Server này CHỈ hỗ trợ SFTP, không có shell. Handler mặc định của russh cho hai loại
    // yêu cầu này cũng "im lặng Ok(())" giống hệt exec_request ở trên — từ chối RÕ RÀNG
    // ngay để không client nào phải chờ timeout mới biết là không hỗ trợ.
    #[allow(clippy::too_many_arguments)]
    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _term: &str,
        _col_width: u32,
        _row_height: u32,
        _pix_width: u32,
        _pix_height: u32,
        _modes: &[(russh::Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_failure(channel)?;
        Ok(())
    }

    async fn shell_request(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_failure(channel)?;
        Ok(())
    }

    // Một số client SFTP (đặc biệt trên di động) không dùng cơ chế "subsystem" chuẩn để
    // mở phiên SFTP, mà lại gửi lệnh EXEC kiểu như chạy trực tiếp "sftp-server" — cách
    // làm này vẫn hợp lệ với giao thức SSH nhưng KHÁC với "subsystem_request" bên dưới.
    // Handler mặc định của russh cho exec là im lặng "Ok(())" — KHÔNG hồi đáp gì cả, nên
    // client cứ treo đó chờ, và (theo đúng log thực tế) phải đợi tới ~20 giây timeout mới
    // chịu thử cách khác — đây chính là nguyên nhân "thiết lập kết nối chậm". Xử lý ngay
    // lập tức thay vì im lặng: nếu lệnh nhắc tới sftp thì mở phiên SFTP luôn (i hệt
    // subsystem_request); lệnh nào khác thì từ chối RÕ RÀNG ngay (server này không hỗ trợ
    // shell/exec khác) để client biết ngay mà không phải chờ.
    async fn exec_request(
        &mut self,
        channel_id: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let cmd = String::from_utf8_lossy(data);
        log::info!(target: "app", "[{:?}] Client yeu cau exec: '{}'", self.peer, cmd);
        if cmd.to_lowercase().contains("sftp") {
            session.channel_success(channel_id)?;
            self.start_sftp_on_current_channel().await;
        } else {
            log::warn!(target: "app", "[{:?}] Tu choi exec '{}' (chi ho tro sftp)", self.peer, cmd);
            session.channel_failure(channel_id)?;
        }
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        channel_id: ChannelId,
        name: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        log::info!(target: "app", "[{:?}] Client yeu cau subsystem: '{}'", self.peer, name);
        if name == "sftp" {
            session.channel_success(channel_id)?;
            self.start_sftp_on_current_channel().await;
        } else {
            log::warn!(target: "app", "[{:?}] Tu choi subsystem '{}' (chi ho tro 'sftp')", self.peer, name);
            session.channel_failure(channel_id)?;
        }
        Ok(())
    }
}

impl SshSession {
    /// Chạy phiên SFTP trên channel vừa lưu ở `channel_open_session` — dùng chung cho cả
    /// hai đường vào phiên SFTP: qua "subsystem" (chuẩn) hoặc qua "exec sftp-server"
    /// (cách một số client di động dùng thay thế).
    async fn start_sftp_on_current_channel(&mut self) {
        if let Some(channel) = self.channel.take() {
            log::info!(target: "app", "[{:?}] Bat dau phien SFTP", self.peer);
            let handler = SftpHandler::new(
                self.root.clone(),
                self.clients.clone(),
                self.client_id.unwrap_or(0),
            );
            russh_sftp::server::run(channel.into_stream(), handler).await;
            log::info!(target: "app", "[{:?}] Phien SFTP ket thuc", self.peer);
        }
    }
}

/// Từ chối rõ ràng, kèm gợi ý "chỉ còn cách dùng mật khẩu" — giúp mọi client (kể cả
/// những thư viện SFTP kém trên di động) rơi xuống thử mật khẩu ngay lập tức thay vì
/// coi việc bị từ chối publickey là lỗi và dừng kết nối.
fn password_only_rejection() -> Auth {
    let mut methods = MethodSet::empty();
    methods.push(MethodKind::Password);
    Auth::Reject {
        proceed_with_methods: Some(methods),
        partial_success: false,
    }
}
