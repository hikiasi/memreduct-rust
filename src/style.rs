//! Design tokens and drawing primitives.
//!
//! Scales follow Refactoring UI (spacing 4/8/12/16/24/32, two font weights,
//! three text tones, one primary action) with a layered AMOLED-inspired dark
//! palette similar to the Mirrly reference UI.

use crate::win32::{self, HBRUSH, HDC, HFONT, HWND, LOGFONTW, RECT, WCHAR};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: u32,
    pub surface: u32,
    pub surface_high: u32,
    pub surface_hover: u32,
    pub border: u32,
    pub text: u32,
    pub text_muted: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub accent_pressed: u32,
    pub accent_text: u32,
    pub warning: u32,
    pub danger: u32,
}

pub const DARK: Palette = Palette {
    bg: win32::rgb(0x10, 0x10, 0x12),
    surface: win32::rgb(0x18, 0x18, 0x1C),
    surface_high: win32::rgb(0x20, 0x20, 0x26),
    surface_hover: win32::rgb(0x26, 0x26, 0x2E),
    border: win32::rgb(0x2E, 0x2E, 0x36),
    text: win32::rgb(0xF5, 0xF5, 0xF7),
    text_muted: win32::rgb(0xB1, 0xB7, 0xC5),
    accent: win32::rgb(0x73, 0xE6, 0xBA),
    accent_hover: win32::rgb(0x33, 0xF0, 0xC2),
    accent_pressed: win32::rgb(0x00, 0xB8, 0x8D),
    accent_text: win32::rgb(0x06, 0x16, 0x12),
    warning: win32::rgb(0xFF, 0xB0, 0x20),
    danger: win32::rgb(0xFF, 0x3B, 0x5C),
};

pub const LIGHT: Palette = Palette {
    bg: win32::rgb(0xF4, 0xF5, 0xF7),
    surface: win32::rgb(0xFF, 0xFF, 0xFF),
    surface_high: win32::rgb(0xEE, 0xF0, 0xF3),
    surface_hover: win32::rgb(0xE6, 0xE9, 0xEE),
    border: win32::rgb(0xD4, 0xD8, 0xE0),
    text: win32::rgb(0x16, 0x18, 0x1F),
    text_muted: win32::rgb(0x5A, 0x60, 0x6E),
    accent: win32::rgb(0x00, 0x76, 0x60),
    accent_hover: win32::rgb(0x00, 0x80, 0x65),
    accent_pressed: win32::rgb(0x00, 0x80, 0x60),
    accent_text: win32::rgb(0xFF, 0xFF, 0xFF),
    warning: win32::rgb(0xC7, 0x7A, 0x00),
    danger: win32::rgb(0xD9, 0x24, 0x45),
};

// Spacing scale (design pixels at 96 DPI)
pub const SP_2: i32 = 8;
pub const SP_3: i32 = 12;
pub const SP_4: i32 = 16;

pub fn scale(value: i32, dpi: u32) -> i32 {
    (value as i64 * dpi as i64 / 96).max(0) as i32
}

pub fn font(dpi: u32, size_pt: i32, bold: bool) -> HFONT {
    let mut logfont = LOGFONTW::default();
    let face = win32::wide("Segoe UI");
    logfont.lf_face_name[..face.len().min(32)].copy_from_slice(&face[..face.len().min(32)]);
    logfont.lf_height = -(size_pt as i64 * dpi as i64 / 72).max(1) as i32;
    logfont.lf_weight = if bold { 600 } else { 400 };
    logfont.lf_char_set = 1;
    unsafe { win32::CreateFontIndirectW(&logfont) }
}

pub fn brush(color: u32) -> HBRUSH {
    unsafe { win32::CreateSolidBrush(color) }
}

pub fn fill(hdc: HDC, rect: &RECT, color: u32) {
    unsafe {
        let b = brush(color);
        win32::FillRect(hdc, rect, b);
        win32::DeleteObject(b);
    }
}

pub fn rounded(hdc: HDC, rect: &RECT, color: u32, border: u32, radius: i32) {
    unsafe {
        let pen = win32::CreatePen(win32::PS_SOLID, 1, border);
        let old_pen = win32::SelectObject(hdc, pen);
        let b = brush(color);
        let old_brush = win32::SelectObject(hdc, b);
        win32::RoundRect(
            hdc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            radius * 2,
            radius * 2,
        );
        win32::SelectObject(hdc, old_brush);
        win32::SelectObject(hdc, old_pen);
        win32::DeleteObject(b);
        win32::DeleteObject(pen);
    }
}

pub fn line(hdc: HDC, x1: i32, y1: i32, x2: i32, y2: i32, color: u32) {
    unsafe {
        let pen = win32::CreatePen(win32::PS_SOLID, 1, color);
        let old = win32::SelectObject(hdc, pen);
        win32::MoveToEx(hdc, x1, y1, std::ptr::null_mut());
        win32::LineTo(hdc, x2, y2);
        win32::SelectObject(hdc, old);
        win32::DeleteObject(pen);
    }
}

pub fn text(hdc: HDC, value: &str, rect: &mut RECT, fnt: HFONT, color: u32, flags: u32) {
    let wide: Vec<WCHAR> = win32::wide(value);
    unsafe {
        let old = win32::SelectObject(hdc, fnt);
        win32::SetTextColor(hdc, color);
        win32::SetBkMode(hdc, win32::TRANSPARENT);
        win32::DrawTextW(hdc, wide.as_ptr(), -1, rect, flags);
        win32::SelectObject(hdc, old);
    }
}

pub fn hit(rect: &RECT, x: i32, y: i32) -> bool {
    x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom
}

pub fn inset(rect: RECT, left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left: rect.left + left,
        top: rect.top + top,
        right: rect.right - right,
        bottom: rect.bottom - bottom,
    }
}

pub fn client_rect(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    unsafe { win32::GetClientRect(hwnd, &mut rect) };
    rect
}

pub const ACCENTS: [u32; 6] = [
    DARK.accent,
    win32::rgb(104, 178, 255),
    win32::rgb(180, 146, 255),
    win32::rgb(255, 132, 174),
    win32::rgb(255, 177, 89),
    win32::rgb(174, 217, 96),
];
fn blend(a: u32, b: u32, weight: u32) -> u32 {
    let channel =
        |shift: u32| (((a >> shift) & 255) * (100 - weight) + ((b >> shift) & 255) * weight) / 100;
    channel(0) | (channel(8) << 8) | (channel(16) << 16)
}
fn luminance(color: u32) -> f64 {
    let channel = |s: u32| {
        let v = ((color >> s) & 255) as f64 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(0) + 0.7152 * channel(8) + 0.0722 * channel(16)
}
fn themed(dark: bool, color: u32) -> Palette {
    let mut p = if dark { DARK } else { LIGHT };
    let goal = if dark { 0xffffff } else { 0 };
    let mut accent = color & 0xffffff;
    for _ in 0..24 {
        let lum = luminance(accent);
        if (dark && lum >= 0.32) || (!dark && lum <= 0.137) {
            break;
        }
        accent = blend(accent, goal, 10);
    }
    p.accent = accent;
    p.accent_hover = blend(accent, if dark { 0xffffff } else { 0 }, 18);
    p.accent_pressed = blend(
        accent,
        if dark { 0 } else { 0xffffff },
        if dark { 14 } else { 6 },
    );
    p.bg = blend(p.bg, accent, 4);
    p.surface = blend(p.surface, accent, 6);
    p.surface_high = blend(p.surface_high, accent, 10);
    p.surface_hover = blend(p.surface_hover, accent, 15);
    p.border = blend(p.border, accent, 13);
    p
}
thread_local! {static THEME:std::cell::Cell<Option<Palette>>=const{std::cell::Cell::new(None)};}
pub fn palette() -> Palette {
    THEME.with(|slot| {
        *slot.get().get_or_insert_with(|| {
            let p = themed(
                crate::config::get_bool("UseDarkTheme", true),
                crate::config::get_ulong("ThemeAccent", DARK.accent),
            );
            slot.set(Some(p));
            p
        })
    })
}
pub fn reset_palette() {
    THEME.with(|s| s.set(None));
}
#[test]
fn accent_contrast() {
    for color in ACCENTS.into_iter().chain([0, 0xffffff, 0x808080]) {
        for dark in [true, false] {
            let p = themed(dark, color);
            let a = luminance(p.accent);
            let b = luminance(p.accent_text);
            assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5);
        }
    }
}
