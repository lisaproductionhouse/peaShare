//! `SftpHandler` — xử lý các lệnh SFTP (open/read/write/list/xoá/đổi tên...) và ánh xạ
//! chúng vào thư mục thật trên đĩa. Giống hệt tinh thần của `DynamicFilesystem` ở bản
//! FTP trước: KHÔNG cố định thư mục gốc lúc khởi tạo, mà đọc lại `Arc<RwLock<PathBuf>>`
//! dùng chung với GUI ở MỖI lệnh — nên đổi thư mục có hiệu lực ngay, không cần server
//! khởi động lại, không cần điện thoại kết nối lại.
//!
//! Client SFTP luôn thấy một hệ thống file "ảo" bắt đầu từ "/". `resolve()` bên dưới
//! dịch đường dẫn ảo đó sang đường dẫn thật trên đĩa, đồng thời CHẶN mọi thành phần
//! ".." để không cho client thoát ra ngoài thư mục đang chia sẻ.
//!
//! Mỗi lần mở/đọc/ghi/đóng file, tiến trình được cập nhật vào `ConnectedClients` dùng
//! chung với GUI (xem `clients::TransferProgress`) — để cửa sổ app hiện được thanh tiến
//! trình + số file đã truyền cho từng thiết bị, gần như thời gian thực.

use super::clients::{self, ConnectedClients, SharedRoot, TransferDirection, TransferProgress};
use russh_sftp::protocol::{
    Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, Status, StatusCode,
};
use std::collections::HashMap;
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tokio::fs;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

/// Giới hạn số byte đọc mỗi lần READ, phòng client gửi `len` bất thường lớn.
const MAX_READ_CHUNK: u32 = 256 * 1024;
/// Số mục tối đa trả về mỗi lần READDIR (SFTP cho phép chia nhỏ, tránh 1 gói tin quá lớn).
const READDIR_BATCH: usize = 200;

pub struct SftpHandler {
    root: SharedRoot,
    clients: ConnectedClients,
    client_id: u64,
    next_handle: u64,
    open_files: HashMap<String, fs::File>,
    // Danh sách entry đã liệt kê sẵn + con trỏ vị trí đọc tiếp theo.
    open_dirs: HashMap<String, (Vec<File>, usize)>,
}

impl SftpHandler {
    pub fn new(root: SharedRoot, clients: ConnectedClients, client_id: u64) -> Self {
        Self {
            root,
            clients,
            client_id,
            next_handle: 0,
            open_files: HashMap::new(),
            open_dirs: HashMap::new(),
        }
    }

    fn new_handle(&mut self) -> String {
        self.next_handle += 1;
        format!("h{}", self.next_handle)
    }

    fn current_root(&self) -> PathBuf {
        self.root.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Dịch đường dẫn ẢO của client (luôn bắt đầu từ "/") sang đường dẫn THẬT trên đĩa,
    /// dựa trên thư mục gốc HIỆN TẠI. Từ chối mọi request có thành phần ".." — đây là
    /// tuyến phòng thủ chính chống thoát khỏi thư mục chia sẻ.
    ///
    /// LỖ HỔNG ĐÃ SỬA (nghiêm trọng, chỉ xảy ra trên Windows): chỉ chặn ".." là CHƯA ĐỦ.
    /// `PathBuf::push` có một hành vi đặc biệt — nếu chuỗi được push là một đường dẫn TUYỆT
    /// ĐỐI hoặc có "prefix" ổ đĩa kiểu Windows, nó sẽ THAY THẾ HOÀN TOÀN `real` thay vì nối
    /// vào (xem tài liệu chính thức của `std::path::PathBuf::push`). Nghĩa là một client có
    /// thể gửi tên "file" dạng "C:" hoặc "C:\Windows\System32\..." — hoàn toàn KHÔNG chứa
    /// ".." dưới dạng một thành phần tách theo "/" — để thoát HẲN khỏi thư mục đang chia sẻ,
    /// đọc/ghi bất kỳ đâu trên ổ đĩa. Chặn bằng cách: mỗi thành phần (sau khi tách theo "/")
    /// CHỈ được chấp nhận nếu bản thân nó phân tích thành ĐÚNG MỘT `Component::Normal` — loại
    /// bỏ mọi prefix ổ đĩa, gốc tuyệt đối, hoặc dấu "\" ẩn bên trong lách qua bước tách "/".
    /// Trên Unix, kiểm tra này gần như không đổi hành vi (một chuỗi không chứa "/" luôn là
    /// đúng một `Normal`, kể cả khi có dấu ":" hay "\" — đây là ký tự tên file bình thường).
    fn resolve(&self, client_path: &str) -> Result<PathBuf, StatusCode> {
        let mut real = self.current_root();
        for part in client_path.split('/') {
            if part.is_empty() || part == "." {
                continue;
            }
            if part == ".." {
                return Err(StatusCode::PermissionDenied);
            }
            let mut components = Path::new(part).components();
            match (components.next(), components.next()) {
                (Some(std::path::Component::Normal(_)), None) => {}
                _ => return Err(StatusCode::PermissionDenied),
            }
            real.push(part);
        }
        Ok(real)
    }

    /// Chuẩn hoá một đường dẫn ẢO (dùng cho `realpath`) — KHÔNG bao giờ trả về đường dẫn
    /// thật trên đĩa cho client, chỉ trả về dạng "/..." đã gọn gàng, kẹp ở gốc "/".
    fn normalize_virtual(path: &str) -> String {
        let mut stack: Vec<&str> = Vec::new();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    stack.pop();
                }
                p => stack.push(p),
            }
        }
        format!("/{}", stack.join("/"))
    }

    /// Bắt đầu theo dõi tiến trình một file vừa mở (thêm vào danh sách "đang truyền"
    /// của đúng thiết bị này trên GUI). Nếu có đợt truyền đang treo (`pending_batch`) và
    /// khoảng cách kể từ hoạt động gần nhất còn NGẮN (< `BATCH_GAP_THRESHOLD`), file này
    /// được GỘP vào đợt đó; nếu đợt treo đã quá cũ, chốt nó vào `last_completed` trước
    /// rồi mới bắt đầu đợt mới.
    fn start_transfer(
        &mut self,
        handle: &str,
        filename: &str,
        direction: TransferDirection,
        bytes_total: Option<u64>,
    ) {
        if let Ok(mut list) = self.clients.lock() {
            if let Some(c) = list.iter_mut().find(|c| c.id == self.client_id) {
                let continue_existing = c
                    .pending_batch
                    .as_ref()
                    .is_some_and(|b| b.last_activity_at.elapsed() < clients::BATCH_GAP_THRESHOLD);
                if continue_existing {
                    // Vẫn cùng một đợt — cập nhật tên file thành file MỚI NHẤT vừa mở.
                    if let Some(batch) = c.pending_batch.as_mut() {
                        batch.last_filename = filename.to_string();
                    }
                } else {
                    if let Some(batch) = c.pending_batch.take() {
                        c.last_completed = Some(batch.into_summary());
                    }
                    c.pending_batch = Some(clients::PendingBatch {
                        started_at: Instant::now(),
                        last_activity_at: Instant::now(),
                        bytes: 0,
                        files: 0,
                        last_filename: filename.to_string(),
                        direction,
                    });
                }

                c.active_transfers.push(TransferProgress {
                    handle: handle.to_string(),
                    filename: filename.to_string(),
                    direction,
                    bytes_done: 0,
                    bytes_total,
                    speed_bps: 0.0,
                    last_sample_at: Instant::now(),
                    last_sample_bytes: 0,
                });
            }
        }
    }

    /// Cập nhật số byte đã truyền của một file đang theo dõi (gọi mỗi lần đọc/ghi), đồng
    /// thời tính lại tốc độ hiện tại (làm mượt bằng trung bình động — tránh giật cục nếu
    /// 2 lần gọi liên tiếp cách nhau quá ngắn).
    fn update_transfer(&self, handle: &str, bytes_done: u64) {
        if let Ok(mut list) = self.clients.lock() {
            if let Some(c) = list.iter_mut().find(|c| c.id == self.client_id) {
                if let Some(t) = c.active_transfers.iter_mut().find(|t| t.handle == handle) {
                    let now = Instant::now();
                    let dt = now.duration_since(t.last_sample_at).as_secs_f64();
                    // Chỉ đo lại tốc độ nếu đã trôi qua đủ lâu (>=50ms) kể từ lần đo trước,
                    // để tránh chia cho khoảng thời gian quá nhỏ gây ra số tốc độ nhảy vọt
                    // vô nghĩa giữa hai lần đọc/ghi sát nhau.
                    if dt >= 0.05 {
                        let delta_bytes = bytes_done.saturating_sub(t.last_sample_bytes) as f64;
                        let instant_speed = delta_bytes / dt;
                        t.speed_bps = if t.speed_bps <= 0.0 {
                            instant_speed
                        } else {
                            t.speed_bps * 0.7 + instant_speed * 0.3
                        };
                        t.last_sample_at = now;
                        t.last_sample_bytes = bytes_done;
                    }
                    t.bytes_done = t.bytes_done.max(bytes_done);
                }
            }
        }
    }

    /// Kết thúc theo dõi một file (đóng lại) — gỡ khỏi danh sách "đang truyền", tăng bộ
    /// đếm "đã truyền xong" của thiết bị, và cộng dồn vào đợt đang treo (`pending_batch`).
    /// KHÔNG chốt tổng kết ngay ở đây — việc chốt do tác vụ quét định kỳ hoặc lúc ngắt
    /// kết nối đảm nhiệm (xem `clients::sweep_stale_batches`), để còn cơ hội gộp thêm các
    /// file tiếp theo nếu chúng đến trong khoảng cách gần.
    fn finish_transfer(&mut self, handle: &str) {
        if let Ok(mut list) = self.clients.lock() {
            if let Some(c) = list.iter_mut().find(|c| c.id == self.client_id) {
                let done_bytes = c
                    .active_transfers
                    .iter()
                    .find(|t| t.handle == handle)
                    .map(|t| t.bytes_done);
                let had = done_bytes.is_some();
                c.active_transfers.retain(|t| t.handle != handle);

                if let (Some(bytes), Some(batch)) = (done_bytes, c.pending_batch.as_mut()) {
                    batch.bytes += bytes;
                    batch.files += 1;
                    batch.last_activity_at = Instant::now();
                }
                if had {
                    c.files_completed += 1;
                    c.batch_completed += 1;
                }
            }
        }
    }

    /// Ghi nhận "ước tính tổng số file" mỗi khi điện thoại liệt kê một thư mục — suy đoán
    /// hợp lý rằng client sắp copy (một phần hoặc) toàn bộ nội dung thư mục đó. Reset bộ
    /// đếm "đã xong trong đợt này" về 0 mỗi khi có một lượt liệt kê thư mục mới.
    fn note_directory_listing(&self, file_count: usize) {
        if let Ok(mut list) = self.clients.lock() {
            if let Some(c) = list.iter_mut().find(|c| c.id == self.client_id) {
                c.batch_total_hint = Some(file_count);
                c.batch_completed = 0;
            }
        }
    }
}

fn io_err_to_status(e: &std::io::Error) -> StatusCode {
    match e.kind() {
        std::io::ErrorKind::NotFound => StatusCode::NoSuchFile,
        std::io::ErrorKind::PermissionDenied => StatusCode::PermissionDenied,
        _ => StatusCode::Failure,
    }
}

fn ok_status(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: "Ok".to_string(),
        language_tag: "en-US".to_string(),
    }
}

/// Tên file ngắn gọn để hiển thị trên GUI (bỏ phần đường dẫn thư mục).
fn display_name(client_path: &str) -> String {
    PathBuf::from(client_path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| client_path.to_string())
}

impl russh_sftp::server::Handler for SftpHandler {
    type Error = StatusCode;

    fn unimplemented(&self) -> Self::Error {
        StatusCode::OpUnsupported
    }

    async fn open(
        &mut self,
        id: u32,
        filename: String,
        pflags: OpenFlags,
        attrs: FileAttributes,
    ) -> Result<Handle, Self::Error> {
        let path = self.resolve(&filename)?;

        let mut opts = fs::OpenOptions::new();
        if pflags.contains(OpenFlags::READ) {
            opts.read(true);
        }
        if pflags.contains(OpenFlags::WRITE) {
            opts.write(true);
        }
        if pflags.contains(OpenFlags::APPEND) {
            opts.append(true);
        }
        if pflags.contains(OpenFlags::CREATE) {
            if pflags.contains(OpenFlags::EXCLUDE) {
                opts.create_new(true);
            } else {
                opts.create(true);
            }
        }
        if pflags.contains(OpenFlags::TRUNCATE) {
            opts.truncate(true);
        }

        let file = opts.open(&path).await.map_err(|e| io_err_to_status(&e))?;

        // TẢI XUỐNG (điện thoại đọc từ máy tính): ta biết trước tổng dung lượng qua
        // metadata của chính file thật, nên luôn tính được %.
        // TẢI LÊN (điện thoại ghi vào máy tính): giao thức SFTP không bắt buộc client
        // báo trước kích thước — chỉ có nếu client TỰ NGUYỆN gửi kèm "size" trong attrs
        // lúc mở file (một số client làm vậy để xin cấp phát trước dung lượng).
        let direction = if pflags.contains(OpenFlags::WRITE) {
            TransferDirection::Upload
        } else {
            TransferDirection::Download
        };
        let bytes_total = match direction {
            TransferDirection::Download => file.metadata().await.ok().map(|m| m.len()),
            TransferDirection::Upload => attrs.size,
        };

        let handle = self.new_handle();
        self.start_transfer(&handle, &display_name(&filename), direction, bytes_total);
        self.open_files.insert(handle.clone(), file);
        Ok(Handle { id, handle })
    }

    async fn close(&mut self, id: u32, handle: String) -> Result<Status, Self::Error> {
        self.open_files.remove(&handle);
        self.open_dirs.remove(&handle);
        self.finish_transfer(&handle);
        Ok(ok_status(id))
    }

    async fn read(
        &mut self,
        id: u32,
        handle: String,
        offset: u64,
        len: u32,
    ) -> Result<Data, Self::Error> {
        let file = self
            .open_files
            .get_mut(&handle)
            .ok_or(StatusCode::Failure)?;
        file.seek(SeekFrom::Start(offset))
            .await
            .map_err(|e| io_err_to_status(&e))?;

        let len = len.min(MAX_READ_CHUNK) as usize;
        let mut buf = vec![0u8; len];
        let n = file
            .read(&mut buf)
            .await
            .map_err(|e| io_err_to_status(&e))?;
        if n == 0 {
            return Err(StatusCode::Eof);
        }
        buf.truncate(n);
        self.update_transfer(&handle, offset + n as u64);
        Ok(Data { id, data: buf })
    }

    async fn write(
        &mut self,
        id: u32,
        handle: String,
        offset: u64,
        data: Vec<u8>,
    ) -> Result<Status, Self::Error> {
        let file = self
            .open_files
            .get_mut(&handle)
            .ok_or(StatusCode::Failure)?;
        file.seek(SeekFrom::Start(offset))
            .await
            .map_err(|e| io_err_to_status(&e))?;
        let n = data.len() as u64;
        file.write_all(&data)
            .await
            .map_err(|e| io_err_to_status(&e))?;
        self.update_transfer(&handle, offset + n);
        Ok(ok_status(id))
    }

    async fn opendir(&mut self, id: u32, path: String) -> Result<Handle, Self::Error> {
        let real = self.resolve(&path)?;
        let mut rd = fs::read_dir(&real)
            .await
            .map_err(|e| io_err_to_status(&e))?;

        let mut files = Vec::new();
        let mut file_count = 0usize;
        while let Some(entry) = rd.next_entry().await.map_err(|e| io_err_to_status(&e))? {
            let name = entry.file_name().to_string_lossy().into_owned();
            let meta = entry.metadata().await.ok();
            if let Some(meta) = &meta {
                if meta.is_file() {
                    file_count += 1;
                }
            }
            let attrs = meta
                .map(|m| FileAttributes::from(&m))
                .unwrap_or_else(FileAttributes::empty);
            files.push(File::new(name, attrs));
        }

        // Suy đoán: điện thoại liệt kê thư mục thường là bước ngay trước khi copy toàn bộ
        // nội dung — dùng số file (không tính thư mục con) làm ước tính "tổng số file".
        self.note_directory_listing(file_count);

        let handle = self.new_handle();
        self.open_dirs.insert(handle.clone(), (files, 0));
        Ok(Handle { id, handle })
    }

    async fn readdir(&mut self, id: u32, handle: String) -> Result<Name, Self::Error> {
        let (files, cursor) = self.open_dirs.get_mut(&handle).ok_or(StatusCode::Failure)?;
        if *cursor >= files.len() {
            return Err(StatusCode::Eof);
        }
        let end = (*cursor + READDIR_BATCH).min(files.len());
        let batch = files[*cursor..end].to_vec();
        *cursor = end;
        Ok(Name { id, files: batch })
    }

    async fn remove(&mut self, id: u32, filename: String) -> Result<Status, Self::Error> {
        let path = self.resolve(&filename)?;
        fs::remove_file(&path)
            .await
            .map_err(|e| io_err_to_status(&e))?;
        Ok(ok_status(id))
    }

    async fn mkdir(
        &mut self,
        id: u32,
        path: String,
        _attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        let real = self.resolve(&path)?;
        fs::create_dir(&real)
            .await
            .map_err(|e| io_err_to_status(&e))?;
        Ok(ok_status(id))
    }

    async fn rmdir(&mut self, id: u32, path: String) -> Result<Status, Self::Error> {
        let real = self.resolve(&path)?;
        fs::remove_dir(&real)
            .await
            .map_err(|e| io_err_to_status(&e))?;
        Ok(ok_status(id))
    }

    async fn rename(
        &mut self,
        id: u32,
        oldpath: String,
        newpath: String,
    ) -> Result<Status, Self::Error> {
        let old_real = self.resolve(&oldpath)?;
        let new_real = self.resolve(&newpath)?;
        fs::rename(&old_real, &new_real)
            .await
            .map_err(|e| io_err_to_status(&e))?;
        Ok(ok_status(id))
    }

    async fn realpath(&mut self, id: u32, path: String) -> Result<Name, Self::Error> {
        Ok(Name {
            id,
            files: vec![File::dummy(Self::normalize_virtual(&path))],
        })
    }

    async fn stat(&mut self, id: u32, path: String) -> Result<Attrs, Self::Error> {
        let real = self.resolve(&path)?;
        let meta = fs::metadata(&real)
            .await
            .map_err(|e| io_err_to_status(&e))?;
        Ok(Attrs {
            id,
            attrs: FileAttributes::from(&meta),
        })
    }

    async fn lstat(&mut self, id: u32, path: String) -> Result<Attrs, Self::Error> {
        let real = self.resolve(&path)?;
        let meta = fs::symlink_metadata(&real)
            .await
            .map_err(|e| io_err_to_status(&e))?;
        Ok(Attrs {
            id,
            attrs: FileAttributes::from(&meta),
        })
    }

    async fn fstat(&mut self, id: u32, handle: String) -> Result<Attrs, Self::Error> {
        let file = self.open_files.get(&handle).ok_or(StatusCode::Failure)?;
        let meta = file.metadata().await.map_err(|e| io_err_to_status(&e))?;
        Ok(Attrs {
            id,
            attrs: FileAttributes::from(&meta),
        })
    }

    // Cố gắng ở mức tối thiểu: hầu hết client chỉ cần thao tác này KHÔNG báo lỗi để
    // hoàn tất chu trình upload (một số client gọi setstat để chỉnh mtime/size sau khi
    // ghi xong). Ta áp dụng "size" (truncate) nếu có yêu cầu, các thuộc tính khác bỏ qua.
    async fn setstat(
        &mut self,
        id: u32,
        path: String,
        attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        if let Some(size) = attrs.size {
            let real = self.resolve(&path)?;
            let file = fs::OpenOptions::new()
                .write(true)
                .open(&real)
                .await
                .map_err(|e| io_err_to_status(&e))?;
            file.set_len(size).await.map_err(|e| io_err_to_status(&e))?;
        }
        Ok(ok_status(id))
    }

    async fn fsetstat(
        &mut self,
        id: u32,
        handle: String,
        attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        if let Some(size) = attrs.size {
            let file = self.open_files.get(&handle).ok_or(StatusCode::Failure)?;
            file.set_len(size).await.map_err(|e| io_err_to_status(&e))?;
        }
        Ok(ok_status(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, RwLock};

    fn make_handler(root: PathBuf) -> SftpHandler {
        let shared_root: SharedRoot = std::sync::Arc::new(RwLock::new(root));
        let clients: ConnectedClients = std::sync::Arc::new(Mutex::new(Vec::new()));
        SftpHandler::new(shared_root, clients, 1)
    }

    fn test_root() -> PathBuf {
        std::env::temp_dir().join("lan_share_resolve_test_root")
    }

    #[test]
    fn resolve_rejects_parent_dir_component() {
        let h = make_handler(test_root());
        assert!(matches!(
            h.resolve("../secret.txt"),
            Err(StatusCode::PermissionDenied)
        ));
        assert!(matches!(
            h.resolve("con/../../secret.txt"),
            Err(StatusCode::PermissionDenied)
        ));
        assert!(matches!(h.resolve(".."), Err(StatusCode::PermissionDenied)));
    }

    #[test]
    fn resolve_accepts_normal_nested_unicode_paths() {
        let root = test_root();
        let h = make_handler(root.clone());
        assert_eq!(h.resolve("bai_hat.mp3").unwrap(), root.join("bai_hat.mp3"));
        assert_eq!(
            h.resolve("Ảnh/Đà Lạt.jpg").unwrap(),
            root.join("Ảnh").join("Đà Lạt.jpg")
        );
        // "." và các dấu "/" thừa phải được bỏ qua êm, không ảnh hưởng kết quả.
        assert_eq!(
            h.resolve("./con/./file.txt").unwrap(),
            root.join("con").join("file.txt")
        );
        assert_eq!(
            h.resolve("con//file.txt").unwrap(),
            root.join("con").join("file.txt")
        );
    }

    /// Bài test cho ĐÚNG lỗ hổng vừa sửa: một "tên file" mang cú pháp ổ đĩa Windows (không hề
    /// chứa ".." dưới dạng thành phần tách theo "/") không được phép lọt qua. Trước khi sửa,
    /// `real.push("C:")` trên Windows sẽ THAY THẾ hoàn toàn thư mục gốc — thoát sandbox hoàn
    /// toàn. Test này chạy đúng trên MỌI hệ điều hành build (kỳ vọng khác nhau theo `cfg`),
    /// vì bản thân `Path::new("C:").components()` trả về khác nhau giữa Windows và Unix.
    #[test]
    fn resolve_blocks_windows_drive_prefix_escape() {
        let root = test_root();
        let h = make_handler(root.clone());
        let result = h.resolve("C:");
        #[cfg(windows)]
        assert!(
            matches!(result, Err(StatusCode::PermissionDenied)),
            "Phải chặn 'C:' trên Windows (đây là drive prefix, không phải tên file)"
        );
        #[cfg(not(windows))]
        assert_eq!(
            result.unwrap(),
            root.join("C:"),
            "Trên Unix, 'C:' chỉ là một tên file bình thường có dấu hai chấm"
        );
    }

    /// Biến thể nguy hiểm hơn: gửi NGUYÊN một đường dẫn Windows tuyệt đối dùng dấu "\" làm
    /// MỘT thành phần duy nhất (vì "\" không phải là ký tự server tách theo, "/" mới là) —
    /// vẫn không hề chứa ".." nhưng có thể trỏ thẳng tới file hệ thống bất kỳ trên Windows.
    #[test]
    fn resolve_blocks_full_windows_absolute_path_hidden_in_one_component() {
        let root = test_root();
        let h = make_handler(root.clone());
        let result = h.resolve("C:\\Windows\\System32\\config\\SAM");
        #[cfg(windows)]
        assert!(
            matches!(result, Err(StatusCode::PermissionDenied)),
            "Phải chặn đường dẫn tuyệt đối Windows nhét vừa trong 1 component"
        );
        #[cfg(not(windows))]
        assert_eq!(
            result.unwrap(),
            root.join("C:\\Windows\\System32\\config\\SAM"),
            "Trên Unix, dấu '\\' không có ý nghĩa đặc biệt nên đây vẫn chỉ là MỘT tên file hợp lệ nằm trong thư mục gốc"
        );
    }
}
