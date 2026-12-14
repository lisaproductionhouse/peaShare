# peaShare

Ứng dụng desktop chia sẻ một thư mục qua mạng LAN bằng SFTP. Viết bằng Rust, giao diện GPUI (qua
`gpui-kit`).

**Trạng thái:** giao diện đã hoàn chỉnh và chạy với backend giả lập. Lõi SFTP thật sẽ ghép sau; mọi
điểm nối đã được đánh dấu bằng comment `BACKEND-HOOK(<tên>)` (xem phần "Ghép lõi SFTP thật").

## Chạy và build

Yêu cầu: Rust stable từ 1.85 trở lên. Trên Windows cần thêm MSVC build tools và Windows SDK
(GPUI cần, và `rc.exe` trong SDK dùng để nhúng biểu tượng vào file `.exe`).

```text
cargo run                          chạy bản debug
cargo build --release              tạo target\release\peaShare.exe (đã kèm biểu tượng)
cargo test                         toàn bộ test (có biên dịch GPUI nên lâu lần đầu)
cargo test --no-default-features   chỉ test model + backend giả lập, mất vài giây
```

Cửa sổ mặc định 960 x 640, nhỏ nhất 860 x 560 (đổi ở hằng số đầu `src/main.rs`).

## Dùng thử với dữ liệu giả lập

* Bật server mất khoảng 0,7 giây; vài giây sau có thiết bị giả kết nối rồi ngắt kết nối.
* Đặt cổng **8080**, **3389** hoặc **5357** để thấy luồng báo lỗi "cổng đang bị chiếm".
* Gõ cổng không hợp lệ (ví dụ `80`): nhãn và viền ô cổng đỏ lên; rời ô hoặc nhấn Enter thì cổng
  quay về giá trị cũ kèm thông báo lý do. Khi server đang chạy, ô cổng bị khoá (rê chuột vào nút
  +/− để xem lý do).
* Kéo một thư mục từ Explorer vào cửa sổ để đổi thư mục chia sẻ; kéo một tệp để thấy báo lỗi.
* Biến môi trường `PEASHARE_THEME=light` hoặc `dark` để ép giao diện sáng/tối (mặc định theo hệ
  thống, và tự đổi khi người dùng đổi chế độ Windows).

## Cấu trúc

```text
Cargo.toml, build.rs      cấu hình dự án; build.rs nhúng biểu tượng vào .exe (Windows)
assets/icons/             biểu tượng: SVG gốc và ICO nhiều kích thước
src/main.rs               khởi động GPUI, mở cửa sổ
src/model/                state, action, effect, quy tắc cập nhật. Thuần Rust, test được
src/backend/              adapter nối lõi SFTP (hiện là bản giả lập)
src/store.rs              keo dính GPUI: Entity<Store>, chạy Effect
src/ui/                   theme, component dùng chung, bốn khối chức năng, cửa sổ chính
```

Luồng dữ liệu một chiều:

```text
View --Action--> Store::dispatch --> AppState::reduce --> (state mới, Vec<Effect>)
 ^                                                              |
 +-------- vẽ lại từ AppState <---------------------------------+
                                  Store chạy Effect: clipboard, hộp thoại, hẹn giờ, Backend::send
 BackendEvent (mọi luồng) --> kênh --> Action::Backend --> reducer
```

## Ghép lõi SFTP thật

1. Tạo `src/backend/sftp.rs` với một struct (ví dụ `SftpBackend`) implement `model::Backend`.
   `send` phải trả về ngay, không chặn luồng giao diện; việc nặng chạy trên runtime riêng.
2. Đổi **một dòng** trong `backend::create` để trả về `SftpBackend` thay cho `MockBackend`.
3. Báo kết quả bằng cách gọi `EventSink` (an toàn gọi từ mọi luồng):

   | Lệnh nhận được | Sự kiện cần phát |
   |---|---|
   | `StartServer(config)` | `ServerStarted`, hoặc `ServerStartFailed(lý do)` |
   | `StopServer` | `ServerStopped { reason: None }` |
   | `UpdateCredentials`, `UpdateSharedFolder` | không cần; chỉ áp dụng cho kết nối mới |
   | (tự phát sinh) | `DeviceConnected`, `DeviceDisconnected`, `ServerStopped { reason: Some(..) }` |

4. Thay dữ liệu giả lập trong `src/model/mock.rs`: IP LAN thật của máy, thư mục chia sẻ lưu từ lần
   chạy trước, đường dẫn log.
5. Ghi nhật ký kết nối vào `ServerConfig::log_path` (mặc định `connection_log.txt` cạnh `peaShare.exe`).
6. Khi xong có thể xoá `src/backend/mock.rs` (các cổng 8080, 3389, 5357 chỉ là giả lập).

Tìm mọi điểm nối: `grep -rn "BACKEND-HOOK" src/`. Danh sách đầy đủ:

| Điểm nối | Tệp | Việc cần làm khi ghép lõi thật |
|---|---|---|
| **Hợp đồng và điểm thay thế** | | |
| `factory` | `src/backend/mod.rs` | ĐIỂM THAY THẾ DUY NHẤT. Giai đoạn ghép lõi SFTP, trả về `Arc::new(SftpBackend::new(sink))` thay cho `MockBackend`. Model, Store và UI không phải sửa. |
| `factory` | `src/store.rs` | chọn backend thật/giả ở `backend::create`. |
| `backend-trait` | `src/model/bridge.rs` | lõi SFTP thật implement trait này. `send` phải trả về ngay (không chặn luồng UI); kết quả báo qua `EventSink` đã nhận lúc khởi tạo. |
| `effect-backend` | `src/model/effect.rs` | gửi lệnh xuống lõi SFTP. |
| `send-command` | `src/store.rs` | mọi lệnh xuống lõi SFTP đều đi qua dòng này. |
| `backend-event` | `src/model/action.rs` | mọi sự kiện từ lõi SFTP đi vào reducer qua đây. |
| **Lệnh từ giao diện xuống lõi SFTP** | | |
| `start-server` | `src/model/server.rs` | yêu cầu lõi SFTP bắt đầu lắng nghe. Kết quả quay lại qua BackendEvent::ServerStarted hoặc ServerStartFailed. |
| `stop-server` | `src/model/server.rs` | yêu cầu lõi SFTP dừng và ngắt mọi kết nối. Kết quả quay lại qua BackendEvent::ServerStopped. |
| `update-credentials` | `src/model/account.rs` | báo cho lõi SFTP tài khoản mới. Chỉ áp dụng cho các kết nối mở sau thời điểm này; phiên đang chạy giữ nguyên. |
| `update-shared-folder` | `src/model/share.rs` | báo cho lõi SFTP thư mục chia sẻ mới. |
| **Sự kiện từ lõi SFTP lên giao diện** | | |
| `server-started` | `src/model/server.rs` | lõi SFTP báo đã lắng nghe thành công. |
| `server-start-failed` | `src/model/server.rs` | lõi SFTP báo không khởi động được (cổng bị chiếm, thiếu quyền, thư mục không tồn tại…). |
| `server-stopped` | `src/model/server.rs` | lõi SFTP báo đã dừng (theo yêu cầu hoặc do lỗi). |
| `device-connected` | `src/model/connections.rs` | lõi SFTP báo có thiết bị mới vào. Sự kiện đến muộn sau khi server đã tắt thì bỏ qua. |
| `device-disconnected` | `src/model/connections.rs` | lõi SFTP báo một thiết bị đã rời đi. |
| **Dữ liệu ban đầu đang giả lập** | | |
| `initial-data` | `src/model/mock.rs` | khi ghép lõi thật, thay các giá trị giả lập dưới đây bằng dữ liệu thật (IP LAN của máy, thư mục chia sẻ lưu từ lần chạy trước, đường dẫn log do lõi ghi). |
| `lan-address` | `src/model/server.rs` | địa chỉ IP LAN thật của máy. Hiện là giá trị giả lập lấy từ `model::mock`; khi ghép lõi thật, lấy IP từ card mạng đang dùng. |
| `log-file` | `src/model/connections.rs` | đường dẫn file log do lõi SFTP ghi. Hiện chỉ để hiển thị; khi ghép lõi thật, backend nhận đường dẫn này qua `ServerConfig::log_path`. |

## Ghi chú thiết kế

* Công tắc bật/tắt là "vỏ đậu": hạt đậu trượt trong vỏ, đổi màu theo trạng thái. Biểu tượng và logo
  dùng cùng hình ảnh (ba hạt đậu trong một vỏ).
* Bảng màu sáng và tối nằm trong `src/ui/theme.rs`; test kiểm độ tương phản WCAG của từng cặp màu.
* Ô nhập trong GPUI không có kiểu "controlled", nên `BoundInput` giữ ô và state khớp nhau bằng bộ
  đếm `Rev` (xem `src/ui/components/bound_input.rs`).
