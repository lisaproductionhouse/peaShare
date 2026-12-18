# peaShare

Ứng dụng desktop chia sẻ một thư mục qua mạng LAN bằng SFTP. Viết bằng Rust, giao diện GPUI (qua
`gpui-kit`), lõi SSH/SFTP dùng `russh` + `russh-sftp`.

**Trạng thái:** giao diện và lõi SFTP thật đã được ghép với nhau. Bản giả lập (`MockBackend`) vẫn
được giữ lại để thử giao diện và cho các test; mọi điểm nối vẫn được đánh dấu bằng comment
`BACKEND-HOOK(<tên>)` (xem phần "Điểm nối").

## Chạy và build

Yêu cầu: Rust stable (bản mới; cây phụ thuộc của GPUI và `russh` đòi toolchain mới hơn nhiều so với
1.85). Trên Windows cần thêm MSVC build tools và Windows SDK (GPUI cần, và `rc.exe` trong SDK dùng
để nhúng biểu tượng vào file `.exe`).

```text
cargo run                          chạy bản debug
cargo build --release              tạo target\release\peaShare.exe (đã kèm biểu tượng)
cargo test                         toàn bộ test (có biên dịch GPUI nên lâu lần đầu)
cargo test --no-default-features   test model + lõi SFTP, không cần GPUI (CI dùng lệnh này)
```

Cửa sổ mặc định 960 x 640, nhỏ nhất 860 x 560 (đổi ở hằng số đầu `src/main.rs`).

## Dùng thử

1. Mở app: server **tự bật ngay** (Đang khởi động, rồi Đang chạy) với tài khoản, cổng và thư mục
   chia sẻ khôi phục từ lần chạy trước. Địa chỉ `sftp://<IP LAN>:<cổng>` dùng IP thật của máy. Lần
   đầu tiên app tạo tài khoản `user` kèm mật khẩu ngẫu nhiên (xem trong khối Tài khoản) và sinh host
   key nên có thể mất vài giây; Windows cũng có thể hỏi cho phép peaShare qua tường lửa, chọn mạng
   riêng (Private) để thiết bị khác trong LAN kết nối được. Nếu không bật được (cổng bận, thư mục
   chia sẻ không còn...) thì hiện toast lỗi và server ở trạng thái **Đã dừng**; sửa xong bật lại
   bằng nút.
2. Nhập địa chỉ, tên đăng nhập và mật khẩu vào một ứng dụng SFTP trên điện thoại (hoặc
   `sftp -P <cổng> user@<IP>` trên máy khác). Nút bật/tắt dùng để dừng hoặc bật lại server.
3. Đổi thư mục chia sẻ (kéo thả hoặc nút chọn) hay lưu tài khoản mới **có hiệu lực ngay**, không cần
   tắt server và không ngắt thiết bị đang kết nối (tài khoản mới chỉ áp dụng cho lượt đăng nhập kế
   tiếp, phiên đang mở giữ nguyên).
4. Danh sách thiết bị gom theo địa chỉ IP, mỗi IP một hàng, giữ suốt phiên chạy của app:
   * chấm xanh: đang kết nối; chấm xám kèm nhãn "đã ngắt kết nối": đã rời đi. Cùng IP kết nối lại
     thì hàng cũ được cập nhật lại, không thêm hàng mới. Tắt server làm mọi hàng chuyển sang "đã
     ngắt kết nối" nhưng không xoá;
   * khi đang truyền, hàng có hai dòng phụ: tổng của cả đợt (số file xong, dung lượng, tốc độ trung
     bình của thiết bị, ví dụ `Đang nhận · 3 file xong · 8,2 MB · TB 12,4 MB/s`) và file đang truyền
     kèm dung lượng đã truyền / tổng, ví dụ `video.mp4 — 45,2 MB / 120,0 MB`. Client tải lên thường
     không báo trước kích thước nên khi đó chỉ hiện số đã truyền; nếu nhiều file đang truyền song
     song thì hiện file mở sớm nhất kèm `(+N file khác)`;
   * khi truyền xong, dòng file biến mất và còn dòng tổng kết đợt. Các file truyền liên tiếp cách
     nhau dưới 3 giây được gộp thành một đợt, ví dụ `Đã nhận 3 file — 12,0 MB trong 1,4 giây (TB
     8,7 MB/s)`.
5. Biến môi trường `PEASHARE_THEME=light` hoặc `dark` để ép giao diện sáng/tối (mặc định theo hệ
   thống, và tự đổi khi người dùng đổi chế độ Windows).

Để làm giao diện mà không cần mạng thật, đổi hai dòng trong `src/backend/mod.rs` sang
`MockBackend` và `model::mock::initial_state()` (bản giả lập có thiết bị giả, cổng 8080, 3389,
5357 báo "đang bị chiếm").

## Dữ liệu lưu trữ (chạy portable)

Mọi thứ nằm trong thư mục `data/` đặt **cạnh file thực thi** (với `cargo run` là `target\debug\data\`).
Copy cả thư mục chứa file `.exe` sang máy khác là mang theo đủ cấu hình; gỡ app chỉ cần xoá thư mục.

| File | Nội dung |
|---|---|
| `credentials.txt` | hai dòng: tên đăng nhập, mật khẩu (quyền 0600 trên Unix) |
| `last_folder.txt` | thư mục chia sẻ gần nhất; nếu thư mục đó không còn thì rơi về Documents |
| `port.txt` | cổng gần nhất người dùng đã chọn (mặc định 2222) |
| `host_key_ed25519`, `host_key_rsa` | host key (RSA 2048-bit để tương thích client cũ); sinh một lần, lần sau đọc lại nên client không bị cảnh báo "host key đổi" |
| `connection_log.txt` | nhật ký kết nối theo giờ địa phương, tự cắt bớt phần cũ khi vượt 5 MB |

Nếu không tạo/ghi được `data/` (thường do để app trong thư mục cần quyền quản trị như Program Files),
app hiện toast lỗi kèm hướng dẫn và không cho bật server.

## Cấu trúc

```text
Cargo.toml, build.rs      cấu hình dự án; build.rs nhúng biểu tượng vào .exe (Windows)
assets/icons/             biểu tượng: SVG gốc và ICO nhiều kích thước
src/main.rs               khởi động GPUI, mở cửa sổ
src/model/                state, action, effect, quy tắc cập nhật. Thuần Rust, test được
src/backend/              nối UI với lõi SFTP (không biết GPUI)
  mod.rs                    create() và initial_state(): hai điểm nối duy nhất
  sftp/                     lõi SFTP thật
    mod.rs                    SftpBackend: nhận lệnh từ UI, giữ trạng thái bền qua nhiều lần bật/tắt
    runner.rs                 vòng đời server: mở cổng, nạp host key, chấp nhận kết nối, dừng
    session.rs, handler.rs    phiên SSH (chỉ mật khẩu) và giao thức SFTP, chặn thoát thư mục
    clients.rs                theo dõi từng phiên, tiến trình file, gộp đợt truyền (chuyển từ bản EGUI)
    tracker.rs                gom phiên theo IP thành thiết bị, phát sự kiện cho giao diện
  bootstrap.rs              dữ liệu khởi tạo thật: IP LAN, tài khoản/cổng/thư mục đã lưu
  storage.rs, persist.rs    đọc/ghi thư mục data/ (ghi trên luồng riêng)
  filelog.rs                logger ghi file, giờ địa phương, giới hạn 5 MB
  netinfo.rs                lấy IP LAN thật
  mock.rs                   bản giả lập để thử giao diện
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

## Lõi SFTP

* **Bật/tắt.** Mỗi lần bật là một luồng riêng với một Tokio runtime riêng. Tắt server = kết thúc
  vòng chấp nhận kết nối rồi huỷ runtime: mọi phiên đang mở bị cắt, cổng được trả lại ngay. Cổng
  được mở **trước** khi nạp host key nên lỗi "cổng bận" báo ngay.
* **Xác thực.** Chỉ mật khẩu. Đã bỏ kiểu trao đổi khoá group-exchange và thêm `group14-sha1` để các
  app SFTP đời cũ trên điện thoại vẫn bắt tay được; hỗ trợ cả client mở kênh `sftp` qua `exec`.
* **An toàn đường dẫn.** Mọi đường dẫn từ client đi qua `SftpHandler::resolve`, chặn `..` và các
  dạng thoát thư mục đặc thù của Windows (ổ đĩa, đường dẫn tuyệt đối). Có test riêng.
* **Hàng đợi kênh.** `channel_buffer_size = 1024` (mặc định của `russh` là 100). Vòng nhận của russh
  dừng chờ khi hàng đợi đầy; nếu lúc đó luồng SFTP đang chờ client mở rộng cửa sổ gửi thì gói
  `WINDOW_ADJUST` nằm phía sau không bao giờ được đọc và kết nối treo. Gặp khi client gửi dồn dập
  hàng trăm yêu cầu đọc, ví dụ `get` của Python/paramiko với file vài MB trở lên. Với 1024 gói, file
  tới ~34 MB vẫn an toàn kể cả với client kiểu đó; OpenSSH, WinSCP, FileZilla và app di động chỉ gửi
  vài chục yêu cầu cùng lúc nên không bao giờ chạm ngưỡng.
* **Đợt truyền.** Phiên SSH ghi nhận từng file; `tracker.rs` gom mọi phiên của cùng một IP thành một
  thiết bị. Số liệu đẩy lên giao diện tối đa 2 lần/giây và chỉ khi có thay đổi. Hướng của một đợt
  lấy theo file đầu tiên của đợt.
* **Tên thiết bị.** SFTP chỉ cho biết IP nên tên hiển thị là IP và loại máy là "Thiết bị".

### Test

`cargo test --no-default-features` chạy toàn bộ test của model và lõi SFTP, gồm:

* 7 test chuyển nguyên từ bản EGUI (chặn thoát thư mục, quét chốt đợt truyền);
* test lưu trữ (tài khoản, thư mục, cổng, host key), khôi phục dữ liệu lần chạy đầu và các lần sau;
* test `tracker` (gom theo IP, kết nối lại giữ nguyên id, thứ tự sự kiện, tổng kết theo thiết bị);
* test reducer cho thiết bị giữ lại sau khi ngắt, cổng được lưu, thông báo từ lõi.

Test định dạng chữ (`src/ui/format.rs`) thuộc feature `gui` nên chạy bằng `cargo test`.

## Điểm nối

Tìm mọi điểm nối: `grep -rn "BACKEND-HOOK" src/`. Danh sách đầy đủ:

| Điểm nối | Tệp | Nội dung |
|---|---|---|
| **Hợp đồng và điểm thay thế** | | |
| `factory` | `src/backend/mod.rs`, `src/store.rs` | `backend::create` dựng `SftpBackend`; đổi một dòng để quay lại `MockBackend`. |
| `initial-data` | `src/backend/mod.rs`, `src/store.rs` | `backend::initial_state()` dựng state từ dữ liệu thật (thay cho `model::mock::initial_state()`). |
| `backend-trait` | `src/model/bridge.rs` | trait mà lõi implement. `send` phải trả về ngay; kết quả báo qua `EventSink`. |
| `effect-backend`, `send-command` | `src/model/effect.rs`, `src/store.rs` | mọi lệnh xuống lõi đi qua đây. |
| `backend-event` | `src/model/action.rs` | mọi sự kiện từ lõi đi vào reducer qua đây. |
| **Lệnh từ giao diện xuống lõi** | | |
| `auto-start` | `src/store.rs`, `src/model/server.rs` | tự bật server ngay sau khi mở app: `Store::new` gửi `Action::StartServer` (chỉ bật khi đang dừng, không bao giờ tắt). |
| `start-server` | `src/model/server.rs` | bắt đầu lắng nghe. Kết quả: `ServerStarted` hoặc `ServerStartFailed`. |
| `stop-server` | `src/model/server.rs` | dừng và ngắt mọi kết nối. Kết quả: `ServerStopped`. |
| `update-credentials` | `src/model/account.rs` | tài khoản mới: lõi áp dụng cho lượt đăng nhập kế tiếp và lưu lại. |
| `update-shared-folder` | `src/model/share.rs` | thư mục mới: lõi áp dụng ngay (cả phiên đang mở) và lưu lại. |
| `update-port` | `src/model/server.rs` | cổng hợp lệ vừa đổi: lõi lưu lại để khôi phục ở lần mở sau. |
| **Sự kiện từ lõi lên giao diện** | | |
| `server-started`, `server-start-failed`, `server-stopped` | `src/model/server.rs` | trạng thái server. Tắt server hoặc bật lỗi không xoá danh sách thiết bị. |
| `device-connected` | `src/model/connections.rs` | thiết bị (một IP) có kết nối. Cùng IP đã ngắt trước đó thì cập nhật lại hàng cũ. |
| `device-disconnected` | `src/model/connections.rs` | thiết bị hết kết nối: giữ hàng, đánh dấu "đã ngắt kết nối". |
| `device-activity` | `src/model/connections.rs` | số liệu truyền tải theo thiết bị: đang truyền hoặc tổng kết đợt gần nhất. |
| `host-changed` | `src/model/server.rs` | IP LAN của máy đổi (đổi Wi-Fi, bật/tắt VPN): cập nhật địa chỉ hiển thị. |
| `Notice` | `src/model/state.rs` | thông báo không nghiêm trọng từ lõi, ví dụ không ghi được `data/`; hiện bằng toast. |
| **Dữ liệu ban đầu** | | |
| `lan-address` | `src/model/server.rs` | IP LAN thật của máy (`backend/netinfo.rs`), kiểm tra lại mỗi 15 giây. |
| `log-file` | `src/model/connections.rs` | đường dẫn file log: `data/connection_log.txt`. |

## Ghi chú thiết kế

* Công tắc bật/tắt là "vỏ đậu": hạt đậu trượt trong vỏ, đổi màu theo trạng thái. Biểu tượng và logo
  dùng cùng hình ảnh (ba hạt đậu trong một vỏ).
* Bảng màu sáng và tối nằm trong `src/ui/theme.rs`; test kiểm độ tương phản WCAG của từng cặp màu.
* Ô nhập trong GPUI không có kiểu "controlled", nên `BoundInput` giữ ô và state khớp nhau bằng bộ
  đếm `Rev` (xem `src/ui/components/bound_input.rs`).
