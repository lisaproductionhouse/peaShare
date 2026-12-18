//! Keo dính giữa model thuần và GPUI.
//!
//! `Store` là một `Entity` của GPUI, bọc `AppState` cùng backend. View chỉ làm hai việc: đọc
//! `store.read(cx).state()` để vẽ, và gửi `Action` bằng [`StoreExt::dispatch`].
//!
//! Mỗi lần `dispatch`: reducer cập nhật state → `cx.notify()` để view vẽ lại → chạy lần lượt các
//! `Effect` mà reducer yêu cầu (clipboard, hộp thoại, backend, hẹn giờ…). Kết quả của Effect
//! quay lại dưới dạng Action mới.

use std::sync::Arc;

use gpui_kit::{App, AppContext as _, ClipboardItem, Context, Entity, PathPromptOptions};

use crate::backend;
use crate::model::{password, Action, AppState, Backend, BackendEvent, Effect, EventSink};

pub struct Store {
    state: AppState,
    backend: Arc<dyn Backend>,
}

impl Store {
    /// Tạo store với dữ liệu khởi tạo thật (IP LAN, tài khoản/thư mục/cổng đã lưu) và nối backend.
    pub fn new(cx: &mut App) -> Entity<Self> {
        // Backend chạy trên luồng riêng nên đẩy sự kiện qua một kênh; một tác vụ trên luồng
        // giao diện nhận từ kênh rồi đưa vào reducer.
        let (tx, rx) = async_channel::unbounded::<BackendEvent>();
        let sink: EventSink = Arc::new(move |event: BackendEvent| {
            // Gọi được từ mọi luồng. Kênh không giới hạn nên `try_send` không bao giờ chặn.
            let _ = tx.try_send(event);
        });

        // BACKEND-HOOK(factory): chọn backend thật/giả ở `backend::create`.
        let backend = backend::create(sink);

        // BACKEND-HOOK(initial-data): dữ liệu khởi tạo thật từ `backend::initial_state`.
        let store = cx.new(|_cx| Store {
            state: backend::initial_state(),
            backend,
        });

        let weak = store.downgrade();
        cx.spawn(async move |cx| {
            while let Ok(event) = rx.recv().await {
                let delivered = weak
                    .update(cx, |store, cx| store.dispatch(Action::Backend(event), cx))
                    .is_ok();
                if !delivered {
                    break; // Store đã bị giải phóng.
                }
            }
        })
        .detach();

        // BACKEND-HOOK(auto-start): tự bật server SFTP ngay sau khi mở app, qua đúng đường như khi
        // người dùng bấm nút. Cửa sổ chưa vẽ khung đầu tiên nên giao diện hiện ngay "Đang khởi
        // động", không nhấp nháy qua "Đã dừng". Không bật được (cổng bận, thư mục chia sẻ không
        // còn…) thì hiện toast lỗi và server ở trạng thái "Đã dừng" để người dùng sửa rồi bật lại.
        store.update(cx, |store, cx| store.dispatch(Action::StartServer, cx));

        store
    }

    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// Đưa một Action vào reducer, báo view vẽ lại rồi chạy các Effect.
    pub fn dispatch(&mut self, action: Action, cx: &mut Context<Self>) {
        let effects = self.state.reduce(action);
        cx.notify();
        for effect in effects {
            self.run_effect(effect, cx);
        }
    }

    fn run_effect(&mut self, effect: Effect, cx: &mut Context<Self>) {
        match effect {
            // BACKEND-HOOK(send-command): mọi lệnh xuống lõi SFTP đều đi qua dòng này.
            Effect::Backend(command) => self.backend.send(command),
            Effect::CopyToClipboard(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            Effect::GeneratePassword { length } => {
                let mut fill = |buf: &mut [u8]| {
                    getrandom::fill(buf)
                        .expect("không đọc được nguồn ngẫu nhiên của hệ điều hành");
                };
                let password = password::generate(length, &mut fill);
                self.dispatch(Action::PasswordGenerated(password), cx);
            }
            Effect::OpenFolderDialog => Self::open_folder_dialog(cx),
            Effect::Delay { after, action } => {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(after).await;
                    let _ = this.update(cx, |store, cx| store.dispatch(action, cx));
                })
                .detach();
            }
        }
    }

    fn open_folder_dialog(cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Chọn thư mục để chia sẻ".into()),
        });
        cx.spawn(async move |this, cx| {
            // Lỗi (hộp thoại bị đóng bất thường, hệ điều hành báo lỗi) coi như người dùng huỷ.
            let picked = match picker.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                _ => None,
            };
            let _ = this.update(cx, |store, cx| {
                store.dispatch(Action::FolderPicked(picked), cx)
            });
        })
        .detach();
    }
}

/// Cách gửi Action gọn nhất từ view: `store.dispatch(Action::ToggleServer, cx)`.
///
/// Dùng được ở mọi nơi có `&mut App` (trình xử lý `on_click`, `on_drop`…), kể cả khi `cx` là
/// `&mut Context<View>` (tự ép kiểu).
pub trait StoreExt {
    fn dispatch(&self, action: Action, cx: &mut App);
}

impl StoreExt for Entity<Store> {
    fn dispatch(&self, action: Action, cx: &mut App) {
        self.update(cx, |store, cx| store.dispatch(action, cx));
    }
}
