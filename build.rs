//! Script build: nhúng biểu tượng và thông tin phiên bản vào `peaShare.exe` (chỉ khi đích là
//! Windows).
//!
//! GPUI trên Windows lấy biểu tượng cửa sổ từ tài nguyên số 1 của chính file chạy, nên biểu
//! tượng phải được liên kết vào `.exe` lúc build, không gán lúc chạy được. Thông tin hiển thị
//! trong Properties của Explorer đọc từ `[package.metadata.winresource]` trong `Cargo.toml`.
//!
//! Trình biên dịch tài nguyên `rc.exe` đi kèm Windows SDK (đã cần để build GPUI). Nếu thiếu,
//! build vẫn thành công, chỉ là không có biểu tượng.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icons/peaShare.ico");

    #[cfg(windows)]
    embed_windows_resources();
}

#[cfg(windows)]
fn embed_windows_resources() {
    // `build.rs` chạy trên máy host; phải hỏi Cargo xem ĐÍCH biên dịch là hệ điều hành nào.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/icons/peaShare.ico");
    if let Err(error) = resource.compile() {
        println!("cargo:warning=peaShare is built without its icon and version info: {error}");
    }
}
