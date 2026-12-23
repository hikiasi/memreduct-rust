//! Tray icon rendering and balloon notifications.

use crate::config;
use crate::ids;
use crate::meminfo;
use crate::win32::{self, HBITMAP, HDC, HFONT, HICON, LOGFONTW, NOTIFYICONDATAW, RECT, WCHAR};

pub struct TrayState {
    pub hdc: HDC,
    pub hdc_mask: HDC,
    pub hbitmap: HBITMAP,
    pub hbitmap_mask: HBITMAP,
    pub hfont: HFONT,
    pub icon_size: RECT,
    pub ms_prev: u32,
    pub hicon: HICON,
    pub added: bool,
}

impl Default for TrayState {
    fn default() -> Self {
        Self {
            hdc: std::ptr::null_mut(),
            hdc_mask: std::ptr::null_mut(),
            hbitmap: std::ptr::null_mut(),
            hbitmap_mask: std::ptr::null_mut(),
            hfont: std::ptr::null_mut(),
            icon_size: RECT::default(),
            ms_prev: 0,
            hicon: std::ptr::null_mut(),
            added: false,
        }
    }
}

impl TrayState {
    pub fn destroy(&mut self) {
        if !self.hbitmap_mask.is_null() {
            unsafe { win32::DeleteObject(self.hbitmap_mask) };
        }
        if !self.hbitmap.is_null() {
            unsafe { win32::DeleteObject(self.hbitmap) };
        }
        if !self.hfont.is_null() {
            unsafe { win32::DeleteObject(self.hfont) };
        }
        if !self.hdc_mask.is_null() {
            unsafe { win32::DeleteDC(self.hdc_mask) };
        }
        if !self.hdc.is_null() {
            unsafe { win32::DeleteDC(self.hdc) };
        }
        if !self.hicon.is_null() {
            unsafe { win32::DestroyIcon(self.hicon) };
        }
        *self = Self::default();
    }
}

fn scaled(metric: i32, dpi: u32) -> i32 {
    (metric as i64 * dpi as i64 / 96).max(1) as i32
}

pub fn font_init_for_dialog(dpi: u32) -> LOGFONTW {
    font_init(dpi)
}

fn font_init(dpi: u32) -> LOGFONTW {
    let mut font = LOGFONTW::default();
    let face = win32::wide("Lucida Console");
    font.lf_face_name[..face.len().min(32)].copy_from_slice(&face[..face.len().min(32)]);
    font.lf_height = -(8i64 * dpi as i64 / 72).max(1) as i32;
    font.lf_weight = win32::FW_NORMAL;
    font.lf_char_set = win32::DEFAULT_CHARSET;
    font.lf_quality = if config::get_bool("TrayUseAntialiasing", false) {
        win32::CLEARTYPE_QUALITY
    } else {
        win32::NONANTIALIASED_QUALITY
    };

    let stored = config::get_string("TrayFont", "Lucida Console;8;400");
    let parts: Vec<&str> = stored.split(';').collect();
    if let Some(name) = parts.first() {
        let wide = win32::wide(name);
        font.lf_face_name.fill(0);
        font.lf_face_name[..wide.len().min(32)].copy_from_slice(&wide[..wide.len().min(32)]);
    }
    if let Some(size) = parts.get(1).and_then(|s| s.trim().parse::<i64>().ok()) {
        if size > 0 {
            font.lf_height = -(size * dpi as i64 / 72).max(1) as i32;
        }
    }
    if let Some(weight) = parts.get(2).and_then(|s| s.trim().parse::<i32>().ok()) {
        font.lf_weight = weight;
    }
    font
}

pub fn init(state: &mut TrayState, dpi: u32) {
    state.destroy();
    let logfont = font_init(dpi);
    state.hfont = unsafe { win32::CreateFontIndirectW(&logfont) };
    let width = scaled(unsafe { win32::GetSystemMetrics(win32::SM_CXSMICON) }, dpi);
    let height = scaled(unsafe { win32::GetSystemMetrics(win32::SM_CYSMICON) }, dpi);
    state.icon_size = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    let screen = unsafe { win32::GetDC(std::ptr::null_mut()) };
    if screen.is_null() {
        return;
    }
    state.hdc = unsafe { win32::CreateCompatibleDC(screen) };
    state.hdc_mask = unsafe { win32::CreateCompatibleDC(screen) };
    state.hbitmap = unsafe { win32::CreateCompatibleBitmap(screen, width, height) };
    state.hbitmap_mask = unsafe { win32::CreateBitmap(width, height, 1, 1, std::ptr::null()) };
    unsafe { win32::ReleaseDC(std::ptr::null_mut(), screen) };
}

fn draw_background(hdc: HDC, bg: u32, pen: u32, brush: u32, rect: &RECT, round: bool) {
    unsafe {
        let prev_brush = win32::SelectObject(hdc, win32::GetStockObject(win32::DC_BRUSH));
        let prev_pen = win32::SelectObject(hdc, win32::GetStockObject(win32::DC_PEN));
        let prev_bk = win32::SetBkColor(hdc, bg);
        win32::SetDCBrushColor(hdc, bg);
        win32::FillRect(hdc, rect, win32::GetStockObject(win32::DC_BRUSH));
        win32::SetDCPenColor(hdc, pen);
        win32::SetDCBrushColor(hdc, brush);
        if round {
            win32::RoundRect(
                hdc,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                rect.right - 2,
                rect.right / 2,
            );
        } else {
            win32::Rectangle(hdc, rect.left, rect.top, rect.right, rect.bottom);
        }
        win32::SelectObject(hdc, prev_brush);
        win32::SelectObject(hdc, prev_pen);
        win32::SetBkColor(hdc, prev_bk);
    }
}

pub fn create_icon(state: &mut TrayState, percent: u32) -> HICON {
    let mut text_color = config::get_ulong("TrayColorText", ids::TRAY_COLOR_TEXT);
    let mut bg_color = config::get_ulong("TrayColorBg", ids::TRAY_COLOR_BG);
    let mut transparent = config::get_bool("TrayUseTransparency", false);
    let border = config::get_bool("TrayShowBorder", false);
    let round = config::get_bool("TrayRoundCorners", false);
    let percent = if percent == 0 {
        meminfo::get_memory_info().physical_memory.percent
    } else {
        percent
    };
    let danger = percent >= config::danger_value();
    if danger || percent >= config::warning_value() {
        if config::get_bool("TrayChangeBg", true) {
            bg_color = if danger {
                config::get_ulong("TrayColorDanger", ids::TRAY_COLOR_DANGER)
            } else {
                config::get_ulong("TrayColorWarning", ids::TRAY_COLOR_WARNING)
            };
            transparent = false;
        } else {
            text_color = if danger {
                config::get_ulong("TrayColorDanger", ids::TRAY_COLOR_DANGER)
            } else {
                config::get_ulong("TrayColorWarning", ids::TRAY_COLOR_WARNING)
            };
        }
    }

    let text = win32::wide(&percent.to_string());
    let flags = win32::DT_VCENTER
        | win32::DT_CENTER
        | win32::DT_SINGLELINE
        | win32::DT_NOCLIP
        | win32::DT_NOPREFIX;

    unsafe {
        if !state.hdc.is_null() && !state.hbitmap.is_null() {
            let prev_bmp = win32::SelectObject(state.hdc, state.hbitmap);
            let prev_font = win32::SelectObject(state.hdc, state.hfont);
            let prev_mode = win32::SetBkMode(state.hdc, win32::TRANSPARENT);
            draw_background(
                state.hdc,
                bg_color,
                if border { text_color } else { bg_color },
                if transparent { text_color } else { bg_color },
                &state.icon_size,
                round,
            );
            win32::SetTextColor(state.hdc, text_color);
            let mut rect = state.icon_size;
            win32::DrawTextW(state.hdc, text.as_ptr(), -1, &mut rect, flags);
            win32::SetBkMode(state.hdc, prev_mode);
            win32::SelectObject(state.hdc, prev_font);
            win32::SelectObject(state.hdc, prev_bmp);
        }

        if !state.hdc_mask.is_null() && !state.hbitmap_mask.is_null() {
            let prev_bmp = win32::SelectObject(state.hdc_mask, state.hbitmap_mask);
            let prev_font = win32::SelectObject(state.hdc_mask, state.hfont);
            let prev_mode = win32::SetBkMode(state.hdc_mask, win32::TRANSPARENT);
            draw_background(
                state.hdc_mask,
                ids::TRAY_COLOR_WHITE,
                if border {
                    ids::TRAY_COLOR_BLACK
                } else {
                    ids::TRAY_COLOR_WHITE
                },
                if transparent {
                    ids::TRAY_COLOR_WHITE
                } else {
                    ids::TRAY_COLOR_BLACK
                },
                &state.icon_size,
                round,
            );
            win32::SetTextColor(state.hdc_mask, ids::TRAY_COLOR_BLACK);
            let mut rect = state.icon_size;
            win32::DrawTextW(state.hdc_mask, text.as_ptr(), -1, &mut rect, flags);
            win32::SetBkMode(state.hdc_mask, prev_mode);
            win32::SelectObject(state.hdc_mask, prev_font);
            win32::SelectObject(state.hdc_mask, prev_bmp);
        }

        let info = win32::ICONINFO {
            f_icon: win32::TRUE,
            x_hotspot: 0,
            y_hotspot: 0,
            hbm_mask: state.hbitmap_mask,
            hbm_color: state.hbitmap,
        };
        let new_icon = win32::CreateIconIndirect(&info);
        if !new_icon.is_null() {
            if !state.hicon.is_null() {
                win32::DestroyIcon(state.hicon);
            }
            state.hicon = new_icon;
        }
    }
    state.hicon
}

fn copy_into(dst: &mut [WCHAR], src: &[WCHAR]) {
    let n = src.len().min(dst.len().saturating_sub(1));
    dst[..n].copy_from_slice(&src[..n]);
    dst[n] = 0;
}

pub fn set_icon(hwnd: *mut std::ffi::c_void, state: &mut TrayState, tooltip: &str) {
    let mut data = NOTIFYICONDATAW {
        cb_size: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hwnd,
        u_id: ids::UID,
        u_flags: win32::NIF_ICON | win32::NIF_MESSAGE | win32::NIF_TIP,
        u_callback_message: win32::RM_TRAYICON,
        h_icon: state.hicon,
        sz_tip: [0; 128],
        dw_state: 0,
        dw_state_mask: 0,
        sz_info: [0; 256],
        u_version: 0,
        sz_info_title: [0; 64],
        dw_info_flags: 0,
        guid_item: [0; 16],
        h_balloon_icon: std::ptr::null_mut(),
    };
    copy_into(&mut data.sz_tip, &win32::wide(tooltip));
    unsafe {
        if win32::Shell_NotifyIconW(win32::NIM_MODIFY, &data) == win32::FALSE {
            if win32::Shell_NotifyIconW(win32::NIM_ADD, &data) != win32::FALSE {
                state.added = true;
            }
        } else {
            state.added = true;
        }
    }
}

pub fn popup(hwnd: *mut std::ffi::c_void, flags: u32, title: &str, message: &str) {
    let mut data = NOTIFYICONDATAW {
        cb_size: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hwnd,
        u_id: ids::UID,
        u_flags: win32::NIF_INFO,
        u_callback_message: win32::RM_TRAYICON,
        h_icon: std::ptr::null_mut(),
        sz_tip: [0; 128],
        dw_state: 0,
        dw_state_mask: 0,
        sz_info: [0; 256],
        u_version: 0,
        sz_info_title: [0; 64],
        dw_info_flags: flags,
        guid_item: [0; 16],
        h_balloon_icon: std::ptr::null_mut(),
    };
    copy_into(&mut data.sz_info, &win32::wide(message));
    copy_into(&mut data.sz_info_title, &win32::wide(title));
    unsafe {
        win32::Shell_NotifyIconW(win32::NIM_MODIFY, &data);
    }
}

pub fn remove(hwnd: *mut std::ffi::c_void, state: &mut TrayState) {
    let data = NOTIFYICONDATAW {
        cb_size: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hwnd,
        u_id: ids::UID,
        u_flags: 0,
        u_callback_message: 0,
        h_icon: std::ptr::null_mut(),
        sz_tip: [0; 128],
        dw_state: 0,
        dw_state_mask: 0,
        sz_info: [0; 256],
        u_version: 0,
        sz_info_title: [0; 64],
        dw_info_flags: 0,
        guid_item: [0; 16],
        h_balloon_icon: std::ptr::null_mut(),
    };
    unsafe {
        win32::Shell_NotifyIconW(win32::NIM_DELETE, &data);
    }
    state.added = false;
}
