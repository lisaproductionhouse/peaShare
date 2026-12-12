//! Điểm vào của peaShare: khởi động GPUI, tạo store và mở cửa sổ chính.

// Bản release trên Windows: không mở kèm cửa sổ console.
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]
// File chạy tên `peaShare` (để ra đúng `peaShare.exe`) nên tắt cảnh báo về tên crate.
#![allow(non_snake_case)]

use gpui_kit::{
    px, size, App, AppContext as _, Bounds, TaskExt as _, TitlebarOptions, WindowBounds,
    WindowOptions,
};
use peashare_app::store::Store;
use peashare_app::ui::SmokeView;

fn main() {
    gpui_kit::application()
        // Bộ icon dùng chung của gpui-kit; thiếu dòng này các icon của component sẽ trống.
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx: &mut App| {
            gpui_kit::init(cx);

            // Store (state + backend giả lập) sống suốt vòng đời ứng dụng.
            let store = Store::new(cx);

            let bounds = Bounds::centered(None, size(px(960.0), px(700.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("peaShare".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(820.0), px(600.0))),
                ..Default::default()
            };

            // `open_window` mở cửa sổ bất đồng bộ và trả về một Task: phải giữ hoặc detach,
            // nếu không việc mở cửa sổ bị huỷ.
            gpui_kit::open_window(options, cx, move |_window, cx| {
                cx.new(|cx| SmokeView::new(store, cx))
            })
            .detach_and_log_err(cx);
        });
}
