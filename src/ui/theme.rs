//! Hệ thống thiết kế của peaShare: bảng màu, thang chữ và việc đồng bộ theme của gpui-component.
//!
//! # Ý tưởng
//!
//! Tên ứng dụng gợi hình những hạt đậu nằm trong một quả đậu. Công tắc bật/tắt server chính là
//! "vỏ đậu": khi tắt, một hạt đậu nhạt nằm ở đầu vỏ rỗng; khi bật, vỏ đậm lại và hạt đậu sáng lên
//! ở đầu bên kia. Đó là chi tiết duy nhất được phép nổi bật. Mọi thứ còn lại giữ yên lặng: nền
//! xám xanh rất nhạt, chữ xanh rêu đậm thay cho đen tuyền, một màu nhấn xanh lá duy nhất, không
//! đổ bóng, không viền thừa.
//!
//! # Kỹ thuật
//!
//! * [`Tokens`] giữ màu dạng `0xRRGGBB` — nguồn duy nhất cho cả [`Palette`] (dùng trong component
//!   của peaShare) lẫn `ThemeConfig` của gpui-component (nút, ô nhập, tooltip...).
//! * Cả bảng màu sáng và tối được kiểm tra độ tương phản WCAG ngay trong test.
//! * Chữ dùng font hệ thống (hiển thị tiếng Việt tốt nhất). Giá trị người dùng phải gõ lại chính
//!   xác (địa chỉ, tên đăng nhập, mật khẩu, đường dẫn) dùng font đơn cách để không nhầm `0`/`O`.

use std::rc::Rc;

use gpui_kit::component::{Theme, ThemeConfig};
use gpui_kit::{rgb, App, Global, Hsla, Subscription, Window, WindowAppearance};

// ── Thang chữ (px) ──────────────────────────────────────────────────────────────

/// Chú thích rất nhỏ.
pub const CAPTION: f32 = 12.0;
/// Nhãn trường, gợi ý, thông báo.
pub const SMALL: f32 = 13.0;
/// Chữ thường.
pub const BODY: f32 = 14.0;
/// Tiêu đề nhóm.
pub const TITLE: f32 = 16.0;
/// Trạng thái server, địa chỉ kết nối.
pub const HEADLINE: f32 = 20.0;
/// Dòng trạng thái lớn nhất của khối Server.
pub const DISPLAY: f32 = 22.0;
/// Địa chỉ kết nối trong "vé": đủ lớn để đọc, đủ gọn để chung một hàng với ô chọn cổng.
pub const ADDRESS: f32 = 18.0;

/// Font đơn cách theo hệ điều hành.
pub const MONO_FONT: &str = if cfg!(target_os = "windows") {
    "Consolas"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "DejaVu Sans Mono"
};

// ── Màu gốc ─────────────────────────────────────────────────────────────────────

/// Màu dạng `0xRRGGBB`. Tên màu theo vai trò, không theo sắc độ.
#[derive(Debug, Clone, Copy)]
pub struct Tokens {
    pub canvas: u32,
    pub surface: u32,
    pub line: u32,
    pub line_strong: u32,
    pub ink: u32,
    pub ink_soft: u32,
    pub ink_faint: u32,
    pub pea_strong: u32,
    pub pea_wash: u32,
    pub on_pea: u32,
    pub pod_off: u32,
    pub pod_off_line: u32,
    pub pea_off: u32,
    pub pod_busy: u32,
    pub pea_busy: u32,
    pub pod_on: u32,
    pub pod_on_line: u32,
    pub pea_on: u32,
    pub danger: u32,
    pub warning: u32,
    pub info: u32,
}

/// Bảng màu sáng (mặc định).
pub const LIGHT: Tokens = Tokens {
    canvas: 0xF4F6F2,
    surface: 0xFFFFFF,
    line: 0xDDE3D8,
    line_strong: 0x84937B,
    ink: 0x1D2A22,
    ink_soft: 0x46544A,
    ink_faint: 0x5B6A5F,
    pea_strong: 0x37751A,
    pea_wash: 0xE9F3DC,
    on_pea: 0xFFFFFF,
    pod_off: 0xE3E8DE,
    pod_off_line: 0x7F8E76,
    pea_off: 0x74846B,
    pod_busy: 0xD7E3C6,
    pea_busy: 0x5C7C3E,
    pod_on: 0x2F5E20,
    pod_on_line: 0x244A18,
    pea_on: 0xA9DC5E,
    danger: 0xB3362B,
    warning: 0x8A5700,
    info: 0x2D5F8A,
};

/// Bảng màu tối (xanh đen lạnh, không phải đen tuyền).
pub const DARK: Tokens = Tokens {
    canvas: 0x151A1C,
    surface: 0x1D2427,
    line: 0x2D373B,
    line_strong: 0x66756B,
    ink: 0xE8EFE6,
    ink_soft: 0xB7C3B9,
    ink_faint: 0x93A196,
    pea_strong: 0x9ED35A,
    pea_wash: 0x243319,
    on_pea: 0x0F1F08,
    pod_off: 0x232C2F,
    pod_off_line: 0x66756B,
    pea_off: 0x76867B,
    pod_busy: 0x2E3F2A,
    pea_busy: 0x8DB35C,
    pod_on: 0x3B7A28,
    pod_on_line: 0x5FA13F,
    pea_on: 0xC2EC7C,
    danger: 0xFF8A7A,
    warning: 0xF0B955,
    info: 0x7DB4E8,
};

/// Màu đã đổi sang `Hsla` để dùng trực tiếp trong `.bg()`, `.text_color()`, `.border_color()`.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    /// `true` khi đang dùng bảng màu tối.
    pub dark: bool,
    /// Màu gốc `0xRRGGBB`, dùng khi cần nội suy màu (hoạt ảnh).
    pub tokens: Tokens,
    pub canvas: Hsla,
    pub surface: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,
    pub ink: Hsla,
    pub ink_soft: Hsla,
    pub ink_faint: Hsla,
    pub pea_strong: Hsla,
    pub pea_wash: Hsla,
    pub on_pea: Hsla,
    pub pod_off: Hsla,
    pub pod_off_line: Hsla,
    pub pea_off: Hsla,
    pub pod_busy: Hsla,
    pub pea_busy: Hsla,
    pub pod_on: Hsla,
    pub pod_on_line: Hsla,
    pub pea_on: Hsla,
    pub danger: Hsla,
    pub warning: Hsla,
    pub info: Hsla,
}

impl Palette {
    pub fn new(t: &Tokens, dark: bool) -> Self {
        let c = |hex: u32| -> Hsla { rgb(hex).into() };
        Self {
            dark,
            tokens: *t,
            canvas: c(t.canvas),
            surface: c(t.surface),
            line: c(t.line),
            line_strong: c(t.line_strong),
            ink: c(t.ink),
            ink_soft: c(t.ink_soft),
            ink_faint: c(t.ink_faint),
            pea_strong: c(t.pea_strong),
            pea_wash: c(t.pea_wash),
            on_pea: c(t.on_pea),
            pod_off: c(t.pod_off),
            pod_off_line: c(t.pod_off_line),
            pea_off: c(t.pea_off),
            pod_busy: c(t.pod_busy),
            pea_busy: c(t.pea_busy),
            pod_on: c(t.pod_on),
            pod_on_line: c(t.pod_on_line),
            pea_on: c(t.pea_on),
            danger: c(t.danger),
            warning: c(t.warning),
            info: c(t.info),
        }
    }
}

/// Chế độ sáng/tối đang áp dụng. Do chính peaShare quyết định và lưu riêng, không phụ thuộc vào
/// việc gpui-component có cập nhật `Theme::mode` hay không.
struct ActiveMode {
    dark: bool,
}

impl Global for ActiveMode {}

fn is_dark(cx: &App) -> bool {
    cx.try_global::<ActiveMode>().is_some_and(|mode| mode.dark)
}

/// Bảng màu đang dùng (mặc định là bảng sáng cho tới khi `install` được gọi).
pub fn palette(cx: &App) -> Palette {
    if is_dark(cx) {
        Palette::new(&DARK, true)
    } else {
        Palette::new(&LIGHT, false)
    }
}

// ── Đồng bộ với gpui-component ──────────────────────────────────────────────────

/// Đổi mã màu `0xRRGGBB` sang `Hsla`.
pub fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Có dùng bảng màu tối không. Biến môi trường `PEASHARE_THEME=light|dark` để thử nhanh,
/// mặc định theo chế độ của hệ điều hành.
fn wants_dark(appearance: WindowAppearance) -> bool {
    match std::env::var("PEASHARE_THEME").as_deref() {
        Ok("dark") => true,
        Ok("light") => false,
        _ => matches!(
            appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    }
}

/// Áp bảng màu của peaShare lên theme của gpui-component để nút, ô nhập, tooltip... cùng tông.
///
/// Gọi **một lần**, ngay sau `gpui_kit::init(cx)` và trước khi mở cửa sổ. Lúc này chưa có cửa
/// sổ nên chế độ hệ thống có thể chưa chính xác; [`follow_system`] sẽ đối chiếu lại bằng chính
/// cửa sổ ngay khi nó được tạo.
pub fn install(cx: &mut App) {
    let dark = wants_dark(cx.window_appearance());
    apply(cx, dark);
}

/// Đồng bộ với chế độ sáng/tối **của cửa sổ** rồi tiếp tục theo dõi khi người dùng đổi chế độ
/// hệ thống. Giữ `Subscription` trả về cùng vòng đời với cửa sổ.
pub fn follow_system(window: &mut Window, cx: &mut App) -> Subscription {
    sync_with_window(window, cx);
    window.observe_window_appearance(|window, cx| sync_with_window(window, cx))
}

fn sync_with_window(window: &mut Window, cx: &mut App) {
    let dark = wants_dark(window.appearance());
    if dark != is_dark(cx) {
        apply(cx, dark);
        window.refresh();
    }
}

/// Nạp bảng màu sáng hoặc tối vào theme của gpui-component. Nếu cấu hình không áp dụng được thì
/// giữ theme mặc định (giao diện vẫn dùng được).
fn apply(cx: &mut App, dark: bool) {
    cx.set_global(ActiveMode { dark });

    let (tokens, name, mode) = if dark {
        (&DARK, "peaShare tối", "dark")
    } else {
        (&LIGHT, "peaShare sáng", "light")
    };

    match serde_json::from_value::<ThemeConfig>(theme_json(tokens, name, mode, dark)) {
        Ok(config) => {
            Theme::global_mut(cx).apply_config(&Rc::new(config));
        }
        Err(error) => eprintln!(
            "peaShare: không áp dụng được giao diện tuỳ biến, dùng giao diện mặc định ({error})"
        ),
    }
}

fn theme_json(t: &Tokens, name: &str, mode: &str, dark: bool) -> serde_json::Value {
    let hex = |value: u32| format!("#{value:06X}");
    // Sáng: hover/active tối dần; tối: sáng dần.
    let toward = if dark { 0xFFFFFF } else { 0x000000 };
    let primary_hover = mix(t.pea_strong, toward, 0.10);
    let primary_active = mix(t.pea_strong, toward, 0.20);
    // Chữ trên nền trạng thái (danger/warning/info).
    let on_status = if dark { t.canvas } else { t.surface };

    serde_json::json!({
        "name": name,
        "mode": mode,
        "font.size": 14,
        "radius": 8,
        "radius.lg": 12,
        "shadow": false,
        "colors": {
            "background": hex(t.canvas),
            "foreground": hex(t.ink),
            "border": hex(t.line),
            "input.border": hex(t.line_strong),
            "ring": hex(t.pea_strong),
            "primary.background": hex(t.pea_strong),
            "primary.foreground": hex(t.on_pea),
            "primary.hover.background": hex(primary_hover),
            "primary.active.background": hex(primary_active),
            "button.primary.background": hex(t.pea_strong),
            "button.primary.foreground": hex(t.on_pea),
            "button.primary.hover.background": hex(primary_hover),
            "button.primary.active.background": hex(primary_active),
            "secondary.background": hex(t.line),
            "secondary.foreground": hex(t.ink),
            "muted.background": hex(t.line),
            "muted.foreground": hex(t.ink_faint),
            "accent.background": hex(t.pea_wash),
            "accent.foreground": hex(t.ink),
            "link": hex(t.pea_strong),
            "popover.background": hex(t.surface),
            "popover.foreground": hex(t.ink),
            "success.background": hex(t.pea_strong),
            "success.foreground": hex(t.on_pea),
            "danger.background": hex(t.danger),
            "danger.foreground": hex(on_status),
            "warning.background": hex(t.warning),
            "warning.foreground": hex(on_status),
            "info.background": hex(t.info),
            "info.foreground": hex(on_status)
        }
    })
}

// ── Toán màu (thuần, có test) ───────────────────────────────────────────────────

/// Pha `base` về phía `toward` theo tỉ lệ `amount` (0.0–1.0), từng kênh sRGB.
pub fn mix(base: u32, toward: u32, amount: f32) -> u32 {
    let channel = |shift: u32| -> u32 {
        let from = ((base >> shift) & 0xFF) as f32;
        let to = ((toward >> shift) & 0xFF) as f32;
        (from + (to - from) * amount).round().clamp(0.0, 255.0) as u32
    };
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

/// Độ sáng tương đối theo WCAG.
fn relative_luminance(hex: u32) -> f64 {
    let channel = |shift: u32| -> f64 {
        let value = f64::from((hex >> shift) & 0xFF) / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

/// Độ tương phản WCAG giữa hai màu `0xRRGGBB` (từ 1.0 đến 21.0).
pub fn contrast_ratio(a: u32, b: u32) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (lighter, darker) = if la > lb { (la, lb) } else { (lb, la) };
    (lighter + 0.05) / (darker + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (tên cặp, màu chữ/đồ hoạ, màu nền, tương phản tối thiểu).
    /// Chữ thường cần 4.5; chữ chính 7; đồ hoạ trạng thái và viền ô nhập cần 3.
    fn checks(t: &Tokens) -> Vec<(&'static str, u32, u32, f64)> {
        vec![
        ("ink / canvas", t.ink, t.canvas, 7.0),
        ("ink / surface", t.ink, t.surface, 7.0),
        ("ink_soft / canvas", t.ink_soft, t.canvas, 4.5),
        ("ink_soft / surface", t.ink_soft, t.surface, 4.5),
        ("ink_faint / canvas", t.ink_faint, t.canvas, 4.5),
        ("ink_faint / surface", t.ink_faint, t.surface, 4.5),
        ("pea_strong / canvas", t.pea_strong, t.canvas, 4.5),
        ("pea_strong / surface", t.pea_strong, t.surface, 4.5),
        ("pea_strong / pea_wash", t.pea_strong, t.pea_wash, 4.5),
        ("on_pea / pea_strong", t.on_pea, t.pea_strong, 4.5),
        ("ink / pea_wash", t.ink, t.pea_wash, 7.0),
        ("ink_soft / pea_wash", t.ink_soft, t.pea_wash, 4.5),
        ("ink_faint / pea_wash", t.ink_faint, t.pea_wash, 4.5),
        ("danger / canvas", t.danger, t.canvas, 4.5),
        ("danger / surface", t.danger, t.surface, 4.5),
        ("warning / canvas", t.warning, t.canvas, 4.5),
        ("warning / surface", t.warning, t.surface, 4.5),
        ("info / canvas", t.info, t.canvas, 4.5),
        ("info / surface", t.info, t.surface, 4.5),
        ("pod_on / canvas", t.pod_on, t.canvas, 3.0),
        ("pea_on / pod_on", t.pea_on, t.pod_on, 3.0),
        ("pod_off_line / canvas", t.pod_off_line, t.canvas, 3.0),
        ("pea_off / pod_off", t.pea_off, t.pod_off, 3.0),
        ("pea_busy / pod_busy", t.pea_busy, t.pod_busy, 3.0),
        ("line_strong / surface", t.line_strong, t.surface, 3.0),
        ]
    }

    #[test]
    fn both_palettes_meet_contrast_targets() {
        for (name, tokens) in [("sáng", &LIGHT), ("tối", &DARK)] {
            for (pair, fg, bg, minimum) in checks(tokens) {
                let ratio = contrast_ratio(fg, bg);
                assert!(
                    ratio >= minimum,
                    "bảng màu {name}: cặp {pair} chỉ đạt {ratio:.2}, cần {minimum:.1}"
                );
            }
        }
    }

    #[test]
    fn mix_interpolates_each_channel() {
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.0), 0x000000);
        assert_eq!(mix(0x000000, 0xFFFFFF, 1.0), 0xFFFFFF);
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.5), 0x808080);
        assert_eq!(mix(0x102030, 0x102030, 0.7), 0x102030);
    }

    #[test]
    fn contrast_ratio_matches_wcag_reference_values() {
        assert!((contrast_ratio(0x000000, 0xFFFFFF) - 21.0).abs() < 1e-9);
        assert!((contrast_ratio(0x777777, 0x777777) - 1.0).abs() < 1e-9);
    }
}
