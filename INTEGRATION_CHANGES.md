# Ghép lõi SFTP (EGUI) vào bản GPUI: danh sách thay đổi

Tài liệu này liệt kê mọi tệp khác so với bản GPUI gốc để dễ rà soát. Mô tả thiết kế nằm trong
`README.md` (các mục "Dữ liệu lưu trữ", "Lõi SFTP", "Điểm nối").

## Tệp thêm mới (toàn bộ là tầng backend, không biết GPUI)

| Tệp | Nội dung |
|---|---|
| `src/backend/sftp/mod.rs` | `SftpBackend` implement `model::Backend`; trạng thái bền qua nhiều lần bật/tắt |
| `src/backend/sftp/runner.rs` | vòng đời server: mở cổng, nạp host key, chấp nhận kết nối, dừng (runtime riêng mỗi lần bật) |
| `src/backend/sftp/session.rs` | phiên SSH, chỉ mật khẩu (chuyển từ `server.rs` của EGUI) |
| `src/backend/sftp/handler.rs` | giao thức SFTP, `resolve()` chặn thoát thư mục (chuyển từ `sftp.rs` của EGUI, kèm 4 test) |
| `src/backend/sftp/clients.rs` | theo dõi phiên/tiến trình/đợt truyền (chuyển từ `server.rs` của EGUI, kèm 3 test) |
| `src/backend/sftp/tracker.rs` | gom phiên theo IP thành thiết bị, phát `DeviceConnected/Disconnected/Activity` |
| `src/backend/bootstrap.rs` | dữ liệu khởi tạo thật (IP LAN, tài khoản/cổng/thư mục đã lưu, đường dẫn log) |
| `src/backend/storage.rs` | thư mục `data/` portable: tài khoản, thư mục gần nhất, cổng, host key |
| `src/backend/persist.rs` | ghi cấu hình trên luồng riêng, báo lỗi ghi bằng `Notice` |
| `src/backend/filelog.rs` | logger ghi file, giờ địa phương, giới hạn 5 MB (chuyển từ EGUI) |
| `src/backend/netinfo.rs` | lấy IP LAN thật |

## Tệp sửa

| Tệp | Thay đổi |
|---|---|
| `Cargo.toml` | thêm `tokio`, `russh =0.53.0`, `russh-sftp =2.4.0`, `anyhow`, `rand`, `local-ip-address`, `log` (feature `std`), `chrono`. Không thêm `eframe`, `rfd`, `dirs` |
| `src/backend/mod.rs` | `create()` dựng `SftpBackend`; thêm `initial_state()`; `MockBackend` vẫn được xuất ra |
| `src/backend/mock.rs` | một dòng: nhánh `match` thêm lệnh `UpdatePort` |
| `src/model/bridge.rs` | **thêm** lệnh `UpdatePort`; **thêm** sự kiện `DeviceActivity`, `HostChanged`, `Notice` (không sửa/xoá gì có sẵn) |
| `src/model/connections.rs` | thiết bị đã ngắt được giữ lại (đánh dấu "đã ngắt kết nối"); gộp hàng theo IP; số liệu truyền tải theo thiết bị; `count()` chỉ đếm thiết bị đang kết nối |
| `src/model/server.rs` | tắt server/bật lỗi không xoá danh sách thiết bị; gửi `UpdatePort` khi cổng đổi; xử lý `HostChanged` |
| `src/model/state.rs` | thêm `AppState::with_saved` (`AppState::new` giữ nguyên); nhánh `reduce` cho sự kiện mới; test mới |
| `src/model/mod.rs`, `src/model/mock.rs`, `src/lib.rs` | xuất kiểu mới; cập nhật comment |
| `src/store.rs` | `Store::new` dùng `backend::initial_state()` thay cho `mock::initial_state()`, và gửi `Action::StartServer` một lần ngay sau khi dựng store để tự bật server khi mở app |
| `src/model/action.rs` | thêm `Action::StartServer`: chỉ bật khi đang dừng, không bao giờ tắt (khác `ToggleServer`) |
| `src/ui/format.rs` | thêm định dạng dung lượng, tốc độ, thời gian, dòng tổng kết đợt truyền và dòng file đang truyền (có test) |
| `src/ui/sections/connections.rs` | hàng thiết bị: chấm xám và nhãn "đã ngắt kết nối"; khi đang truyền có thêm dòng tổng của đợt và dòng file đang truyền (`tên — đã truyền / tổng`); khi xong chỉ còn dòng tổng kết. Bố cục, cỡ chữ, màu và chiều cao vùng danh sách giữ nguyên |
| `README.md` | cập nhật theo trạng thái đã ghép lõi |

Các test GPUI có sẵn đều giữ nguyên và vẫn đạt (test `devices_follow_server_events` vẫn đúng vì
`count()` chỉ đếm thiết bị đang kết nối).

## Đã kiểm chứng ở đâu

* `cargo test --no-default-features`: 96 test đạt (Rust 1.91 trên Linux), gồm 7 test của EGUI.
* Chạy `SftpBackend` thật với client Python/paramiko và OpenSSH `sftp` 9.6: đăng nhập sai/đúng,
  tải lên/xuống 12 MB và 30 MB (khớp nội dung), chặn `..`, đổi thư mục và tài khoản khi đang có
  kết nối, tắt server cắt mọi phiên và trả cổng, bật lại, báo lỗi thư mục sai và cổng bận, thiếu
  quyền ghi `data/`, khôi phục dữ liệu ở lần mở sau.
* **Chưa biên dịch được** phần cần GPUI (`store.rs`, `ui/`) trong môi trường này; các thay đổi ở đó
  nhỏ và theo đúng mẫu đã có, riêng `ui/format.rs` đã chạy test độc lập. Cần chạy `cargo build` và
  `cargo test` trên máy bạn để xác nhận.
