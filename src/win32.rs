//! Minimal raw Win32/NT bindings used by the Rust port.
//! No external crates: every declaration lives here so the GNU toolchain can
//! link the PE binary without an import-library generator.

#![allow(non_camel_case_types, dead_code)]

use std::ffi::c_void;

/// Encode a Rust string as a NUL-terminated UTF-16 buffer for Win32 APIs.
pub fn wide(value: &str) -> Vec<WCHAR> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Encode a Rust string as UTF-16 without adding a terminator.
pub fn wide_unterminated(value: &str) -> Vec<WCHAR> {
    value.encode_utf16().collect()
}

/// Decode a NUL-terminated UTF-16 buffer from Win32.
pub fn from_wide(value: &[WCHAR]) -> String {
    let end = value.iter().position(|c| *c == 0).unwrap_or(value.len());
    String::from_utf16_lossy(&value[..end])
}

pub type HANDLE = *mut c_void;
pub type HWND = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type HDC = *mut c_void;
pub type HBITMAP = *mut c_void;
pub type HICON = *mut c_void;
pub type HFONT = *mut c_void;
pub type HBRUSH = *mut c_void;
pub type HPEN = *mut c_void;
pub type HMENU = *mut c_void;
pub type HGDIOBJ = *mut c_void;
pub type ATOM = u16;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type UINT = u32;
pub type INT = i32;
pub type BOOL = i32;
pub type DWORD = u32;
pub type LONG = i32;
pub type ULONG = u32;
pub type ULONG64 = u64;
pub type COLORREF = u32;
pub type NTSTATUS = i32;
pub type WCHAR = u16;

pub const TRUE: BOOL = 1;
pub const FALSE: BOOL = 0;
pub const NULL: *mut c_void = std::ptr::null_mut();
pub const INVALID_HANDLE_VALUE: HANDLE = (-1isize) as HANDLE;

pub const STATUS_SUCCESS: NTSTATUS = 0;
pub const STATUS_UNSUCCESSFUL: NTSTATUS = 0xC0000001u32 as i32;
pub const STATUS_CANCELLED: NTSTATUS = 0xC0000120u32 as i32;
pub const STATUS_NOT_SUPPORTED: NTSTATUS = 0xC00000BBu32 as i32;
pub const STATUS_INVALID_PARAMETER: NTSTATUS = 0xC000000Du32 as i32;
pub const STATUS_INFO_LENGTH_MISMATCH: NTSTATUS = 0xC0000004u32 as i32;
pub const STATUS_OBJECT_NAME_NOT_FOUND: NTSTATUS = 0xC0000034u32 as i32;

pub fn nt_success(status: NTSTATUS) -> bool {
    status >= 0
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: LONG,
    pub y: LONG,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: LONG,
    pub top: LONG,
    pub right: LONG,
    pub bottom: LONG,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: UINT,
    pub wparam: WPARAM,
    pub lparam: LPARAM,
    pub time: DWORD,
    pub pt: POINT,
}

#[repr(C)]
pub struct WNDCLASSEXW {
    pub cb_size: UINT,
    pub style: UINT,
    pub lpfn_wnd_proc: Option<unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT>,
    pub cb_cls_extra: INT,
    pub cb_wnd_extra: INT,
    pub h_instance: HINSTANCE,
    pub h_icon: HICON,
    pub h_cursor: HANDLE,
    pub hbr_background: HBRUSH,
    pub lpsz_menu_name: *const WCHAR,
    pub lpsz_class_name: *const WCHAR,
    pub h_icon_sm: HICON,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LOGFONTW {
    pub lf_height: LONG,
    pub lf_width: LONG,
    pub lf_escapement: LONG,
    pub lf_orientation: LONG,
    pub lf_weight: LONG,
    pub lf_italic: u8,
    pub lf_underline: u8,
    pub lf_strike_out: u8,
    pub lf_char_set: u8,
    pub lf_out_precision: u8,
    pub lf_clip_precision: u8,
    pub lf_quality: u8,
    pub lf_face_name: [WCHAR; 32],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ICONINFO {
    pub f_icon: BOOL,
    pub x_hotspot: UINT,
    pub y_hotspot: UINT,
    pub hbm_mask: HBITMAP,
    pub hbm_color: HBITMAP,
}

// ---------------------------------------------------------------------------
// Window / message loop
// ---------------------------------------------------------------------------

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> ATOM;
    pub fn CreateWindowExW(
        dw_ex_style: DWORD,
        lp_class_name: *const WCHAR,
        lp_window_name: *const WCHAR,
        dw_style: DWORD,
        x: INT,
        y: INT,
        width: INT,
        height: INT,
        hwnd_parent: HWND,
        h_menu: HMENU,
        h_instance: HINSTANCE,
        lp_param: *mut c_void,
    ) -> HWND;
    pub fn DefWindowProcW(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    pub fn DestroyWindow(hwnd: HWND) -> BOOL;
    pub fn ShowWindow(hwnd: HWND, cmd: INT) -> BOOL;
    pub fn UpdateWindow(hwnd: HWND) -> BOOL;
    pub fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: UINT, max: UINT) -> BOOL;
    pub fn TranslateMessage(msg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    pub fn PostQuitMessage(exit_code: INT);
    pub fn SetTimer(hwnd: HWND, id: UINT_PTR, elapse: UINT, proc: *mut c_void) -> UINT_PTR;
    pub fn KillTimer(hwnd: HWND, id: UINT_PTR) -> BOOL;
    pub fn IsWindow(hwnd: HWND) -> BOOL;
    pub fn IsIconic(hwnd: HWND) -> BOOL;
    pub fn IsWindowVisible(hwnd: HWND) -> BOOL;
    pub fn SetForegroundWindow(hwnd: HWND) -> BOOL;
    pub fn GetForegroundWindow() -> HWND;
    pub fn SetWindowPos(
        hwnd: HWND,
        after: HWND,
        x: INT,
        y: INT,
        cx: INT,
        cy: INT,
        flags: UINT,
    ) -> BOOL;
    pub fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> BOOL;
    pub fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> BOOL;
    pub fn ClientToScreen(hwnd: HWND, point: *mut POINT) -> BOOL;
    pub fn MoveWindow(hwnd: HWND, x: INT, y: INT, w: INT, h: INT, repaint: BOOL) -> BOOL;
    pub fn MessageBoxW(hwnd: HWND, text: *const WCHAR, caption: *const WCHAR, flags: UINT) -> INT;
    pub fn SendMessageW(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    pub fn PostMessageW(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> BOOL;
    pub fn GetDlgItem(hwnd: HWND, id: INT) -> HWND;
    pub fn SetDlgItemTextW(hwnd: HWND, id: INT, text: *const WCHAR) -> BOOL;
    pub fn GetDlgItemTextW(hwnd: HWND, id: INT, text: *mut WCHAR, max: INT) -> UINT;
    pub fn GetWindowTextLengthW(hwnd: HWND) -> INT;
    pub fn SetWindowTextW(hwnd: HWND, text: *const WCHAR) -> BOOL;
    pub fn IsDlgButtonChecked(hwnd: HWND, id: INT) -> UINT;
    pub fn CheckDlgButton(hwnd: HWND, id: INT, check: UINT) -> BOOL;
    pub fn EnableWindow(hwnd: HWND, enable: BOOL) -> BOOL;
    pub fn IsWindowEnabled(hwnd: HWND) -> BOOL;
    pub fn GetDlgCtrlID(hwnd: HWND) -> INT;
    pub fn SetWindowLongPtrW(hwnd: HWND, index: INT, value: isize) -> isize;
    pub fn GetWindowLongPtrW(hwnd: HWND, index: INT) -> isize;
    pub fn RegisterHotKey(hwnd: HWND, id: INT, modifiers: UINT, vk: UINT) -> BOOL;
    pub fn UnregisterHotKey(hwnd: HWND, id: INT) -> BOOL;
    pub fn GetSystemMetrics(index: INT) -> INT;
    pub fn GetSysColor(index: INT) -> ULONG;
    pub fn GetAsyncKeyState(vk: INT) -> i16;
    pub fn GetCursorPos(point: *mut POINT) -> BOOL;
    pub fn GetCursor() -> HANDLE;
    pub fn SetCursor(cursor: HANDLE) -> HANDLE;
    pub fn LoadCursorW(h_instance: HINSTANCE, name: *const WCHAR) -> HANDLE;
    pub fn GetDC(hwnd: HWND) -> HDC;
    pub fn ReleaseDC(hwnd: HWND, hdc: HDC) -> INT;
    pub fn BeginPaint(hwnd: HWND, paint: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hwnd: HWND, paint: *const PAINTSTRUCT) -> BOOL;
    pub fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: BOOL) -> BOOL;
    pub fn RedrawWindow(hwnd: HWND, rect: *const RECT, region: HANDLE, flags: UINT) -> BOOL;
}

pub type UINT_PTR = usize;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub erase: BOOL,
    pub rc_paint: RECT,
    pub rc_clip: RECT,
    pub restore: BOOL,
    pub reserved: [u8; 32],
}

// ---------------------------------------------------------------------------
// Menus
// ---------------------------------------------------------------------------

#[link(name = "user32")]
extern "system" {
    pub fn CreateMenu() -> HMENU;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn DestroyMenu(menu: HMENU) -> BOOL;
    pub fn AppendMenuW(menu: HMENU, flags: UINT, id: UINT_PTR, text: *const WCHAR) -> BOOL;
    pub fn InsertMenuW(
        menu: HMENU,
        pos: UINT,
        flags: UINT,
        id: UINT_PTR,
        text: *const WCHAR,
    ) -> BOOL;
    pub fn RemoveMenu(menu: HMENU, pos: UINT, flags: UINT) -> BOOL;
    pub fn CheckMenuItem(menu: HMENU, id: UINT, flags: UINT) -> DWORD;
    pub fn EnableMenuItem(menu: HMENU, id: UINT, flags: UINT) -> DWORD;
    pub fn SetMenu(item: HWND, menu: HMENU) -> BOOL;
    pub fn GetMenu(hwnd: HWND) -> HMENU;
    pub fn GetSubMenu(menu: HMENU, pos: INT) -> HMENU;
    pub fn TrackPopupMenu(
        menu: HMENU,
        flags: UINT,
        x: INT,
        y: INT,
        reserved: INT,
        hwnd: HWND,
        rect: *const RECT,
    ) -> BOOL;
    pub fn SetMenuItemInfoW(
        menu: HMENU,
        item: UINT,
        by_position: BOOL,
        info: *const MENUITEMINFOW,
    ) -> BOOL;
    pub fn ModifyMenuW(
        menu: HMENU,
        item: UINT,
        flags: UINT,
        id: UINT_PTR,
        text: *const WCHAR,
    ) -> BOOL;
}

#[repr(C)]
pub struct MENUITEMINFOW {
    pub cb_size: UINT,
    pub f_mask: UINT,
    pub f_type: UINT,
    pub f_state: UINT,
    pub w_id: UINT,
    pub h_sub_menu: HMENU,
    pub hbmp_checked: HBITMAP,
    pub hbmp_unchecked: HBITMAP,
    pub cch: UINT,
    pub dw_item_data: usize,
    pub lp_item_data: *mut c_void,
}

// ---------------------------------------------------------------------------
// GDI
// ---------------------------------------------------------------------------

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn DeleteDC(hdc: HDC) -> BOOL;
    pub fn CreateCompatibleBitmap(hdc: HDC, w: INT, h: INT) -> HBITMAP;
    pub fn CreateBitmap(w: INT, h: INT, planes: UINT, bpp: UINT, bits: *const c_void) -> HBITMAP;
    pub fn SelectObject(hdc: HDC, obj: HGDIOBJ) -> HGDIOBJ;
    pub fn DeleteObject(obj: HGDIOBJ) -> BOOL;
    pub fn CreateFontIndirectW(logfont: *const LOGFONTW) -> HFONT;
    pub fn CreateSolidBrush(color: COLORREF) -> HBRUSH;
    pub fn CreatePen(style: INT, width: INT, color: COLORREF) -> HPEN;
    pub fn MoveToEx(hdc: HDC, x: INT, y: INT, prev: *mut POINT) -> BOOL;
    pub fn LineTo(hdc: HDC, x: INT, y: INT) -> BOOL;
    pub fn SetBkMode(hdc: HDC, mode: INT) -> INT;
    pub fn SetBkColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn SetTextColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn DrawTextW(hdc: HDC, text: *const WCHAR, count: INT, rect: *mut RECT, flags: UINT)
        -> INT;
    pub fn Rectangle(hdc: HDC, left: INT, top: INT, right: INT, bottom: INT) -> BOOL;
    pub fn RoundRect(
        hdc: HDC,
        left: INT,
        top: INT,
        right: INT,
        bottom: INT,
        width: INT,
        height: INT,
    ) -> BOOL;
    pub fn FillRect(hdc: HDC, rect: *const RECT, brush: HBRUSH) -> INT;
    pub fn BitBlt(
        dst: HDC,
        x: INT,
        y: INT,
        w: INT,
        h: INT,
        src: HDC,
        sx: INT,
        sy: INT,
        rop: DWORD,
    ) -> BOOL;
    pub fn GetStockObject(index: INT) -> HGDIOBJ;
    pub fn SetDCPenColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn SetDCBrushColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn CreateIconIndirect(info: *const ICONINFO) -> HICON;
    pub fn DestroyIcon(icon: HICON) -> BOOL;
}

// ---------------------------------------------------------------------------
// Shell / tray
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct NOTIFYICONDATAW {
    pub cb_size: DWORD,
    pub hwnd: HWND,
    pub u_id: UINT,
    pub u_flags: UINT,
    pub u_callback_message: UINT,
    pub h_icon: HICON,
    pub sz_tip: [WCHAR; 128],
    pub dw_state: DWORD,
    pub dw_state_mask: DWORD,
    pub sz_info: [WCHAR; 256],
    pub u_version: UINT,
    pub sz_info_title: [WCHAR; 64],
    pub dw_info_flags: DWORD,
    pub guid_item: [u8; 16],
    pub h_balloon_icon: HICON,
}

#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(message: DWORD, data: *const NOTIFYICONDATAW) -> BOOL;
    pub fn ShellExecuteW(
        hwnd: HWND,
        operation: *const WCHAR,
        file: *const WCHAR,
        params: *const WCHAR,
        directory: *const WCHAR,
        show_cmd: INT,
    ) -> HINSTANCE;
    pub fn CommandLineToArgvW(cmdline: *const WCHAR, count: *mut INT) -> *mut *mut WCHAR;
    pub fn SHGetFolderPathW(
        hwnd: HWND,
        csidl: INT,
        token: HANDLE,
        flags: DWORD,
        path: *mut WCHAR,
    ) -> i32;
}

// ---------------------------------------------------------------------------
// Common controls / list view
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Default)]
pub struct LVCOLUMNW {
    pub mask: UINT,
    pub fmt: INT,
    pub cx: INT,
    pub psz_text: *mut WCHAR,
    pub cch_text_max: INT,
    pub i_sub_item: INT,
    pub i_image: INT,
    pub i_order: INT,
    pub i_type: INT,
    pub cch_filter: INT,
    pub p_filter: *mut c_void,
    pub state: UINT,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LVITEMW {
    pub mask: UINT,
    pub i_item: INT,
    pub i_sub_item: INT,
    pub state: UINT,
    pub state_mask: UINT,
    pub psz_text: *mut WCHAR,
    pub cch_text_max: INT,
    pub i_image: INT,
    pub l_param: isize,
    pub i_indent: INT,
    pub i_group_id: INT,
    pub c_columns: UINT,
    pub pu_columns: *mut UINT,
    pub pi_col_fmt: *mut INT,
    pub i_group: INT,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LVGROUP {
    pub cb_size: UINT,
    pub mask: UINT,
    pub psz_header: *mut WCHAR,
    pub cch_header: INT,
    pub psz_footer: *mut WCHAR,
    pub cch_footer: INT,
    pub i_group_id: INT,
    pub state_mask: UINT,
    pub state: UINT,
    pub u_align: UINT,
    pub psz_subtitle: *mut WCHAR,
    pub cch_subtitle: UINT,
    pub psz_task: *mut WCHAR,
    pub cch_task: UINT,
    pub psz_description_top: *mut WCHAR,
    pub cch_description_top: UINT,
    pub psz_description_bottom: *mut WCHAR,
    pub cch_description_bottom: UINT,
    pub i_title_image: INT,
    pub i_extended_image: INT,
    pub i_first_item: INT,
    pub c_items: UINT,
    pub psz_subset_title: *mut WCHAR,
    pub cch_subset_title: UINT,
}

#[repr(C)]
pub struct NMHDR {
    pub hwnd_from: HWND,
    pub id_from: UINT_PTR,
    pub code: UINT,
}

#[repr(C)]
pub struct NMLISTVIEW {
    pub hdr: NMHDR,
    pub i_item: INT,
    pub i_sub_item: INT,
    pub u_new_state: UINT,
    pub u_old_state: UINT,
    pub u_changed: UINT,
    pub pt: POINT,
    pub l_param: isize,
}

#[repr(C)]
pub struct NMLVCUSTOMDRAW {
    pub nmcd: NMCUSTOMDRAW,
    pub clr_text: COLORREF,
    pub clr_text_bk: COLORREF,
    pub i_sub_item: INT,
}

#[repr(C)]
pub struct NMCUSTOMDRAW {
    pub hdr: NMHDR,
    pub dw_draw_stage: DWORD,
    pub hdc: HDC,
    pub rc: RECT,
    pub dw_item_spec: usize,
    pub u_item_state: UINT,
    pub l_iteml_param: LPARAM,
}

#[link(name = "comctl32")]
extern "system" {
    pub fn InitCommonControlsEx(icc: *const INITCOMMONCONTROLSEX) -> BOOL;
}

#[repr(C)]
pub struct INITCOMMONCONTROLSEX {
    pub dw_size: DWORD,
    pub dw_icc: DWORD,
}

// ---------------------------------------------------------------------------
// File / volume APIs
// ---------------------------------------------------------------------------

#[link(name = "kernel32")]
extern "system" {
    pub fn FindFirstVolumeW(name: *mut WCHAR, len: DWORD) -> HANDLE;
    pub fn FindNextVolumeW(handle: HANDLE, name: *mut WCHAR, len: DWORD) -> BOOL;
    pub fn FindVolumeClose(handle: HANDLE) -> BOOL;
    pub fn GetDriveTypeW(root: *const WCHAR) -> UINT;
    pub fn CreateFileW(
        name: *const WCHAR,
        access: DWORD,
        share: DWORD,
        security: *const c_void,
        disposition: DWORD,
        flags: DWORD,
        template: HANDLE,
    ) -> HANDLE;
    pub fn FlushFileBuffers(handle: HANDLE) -> BOOL;
    pub fn CloseHandle(handle: HANDLE) -> BOOL;
    pub fn GetLastError() -> DWORD;
    pub fn GetTickCount64() -> u64;
    pub fn GetUserDefaultUILanguage() -> u16;
    pub fn GetCurrentProcess() -> HANDLE;
    pub fn GetCurrentProcessId() -> DWORD;
    pub fn GetModuleHandleW(name: *const WCHAR) -> HINSTANCE;
    pub fn GetModuleFileNameW(module: HINSTANCE, name: *mut WCHAR, len: DWORD) -> DWORD;
    pub fn GetCommandLineW() -> *const WCHAR;
    pub fn OutputDebugStringW(text: *const WCHAR);
    pub fn GetPrivateProfileStringW(
        section: *const WCHAR,
        key: *const WCHAR,
        default: *const WCHAR,
        buffer: *mut WCHAR,
        buffer_len: DWORD,
        path: *const WCHAR,
    ) -> DWORD;
    pub fn WritePrivateProfileStringW(
        section: *const WCHAR,
        key: *const WCHAR,
        value: *const WCHAR,
        path: *const WCHAR,
    ) -> BOOL;
    pub fn GetPrivateProfileSectionNamesW(
        buffer: *mut WCHAR,
        len: DWORD,
        path: *const WCHAR,
    ) -> DWORD;
    pub fn RegOpenKeyExW(
        key: HANDLE,
        sub_key: *const WCHAR,
        options: DWORD,
        access: DWORD,
        result: *mut HANDLE,
    ) -> i32;
    pub fn RegQueryValueExW(
        key: HANDLE,
        name: *const WCHAR,
        reserved: *mut DWORD,
        kind: *mut DWORD,
        data: *mut u8,
        len: *mut DWORD,
    ) -> i32;
    pub fn RegSetValueExW(
        key: HANDLE,
        name: *const WCHAR,
        reserved: DWORD,
        kind: DWORD,
        data: *const u8,
        len: DWORD,
    ) -> i32;
    pub fn RegDeleteValueW(key: HANDLE, name: *const WCHAR) -> i32;
    pub fn RegCloseKey(key: HANDLE) -> i32;
}

// Token privileges / elevation
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct LUID {
    pub low_part: ULONG,
    pub high_part: LONG,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct LUID_AND_ATTRIBUTES {
    pub luid: LUID,
    pub attributes: DWORD,
}

#[repr(C)]
pub struct TOKEN_PRIVILEGES {
    pub privilege_count: DWORD,
    pub privileges: [LUID_AND_ATTRIBUTES; 2],
}

#[link(name = "advapi32")]
extern "system" {
    pub fn OpenProcessToken(handle: HANDLE, desired: DWORD, token: *mut HANDLE) -> BOOL;
    pub fn LookupPrivilegeValueW(system: *const WCHAR, name: *const WCHAR, luid: *mut LUID)
        -> BOOL;
    pub fn AdjustTokenPrivileges(
        token: HANDLE,
        disable_all: BOOL,
        new_state: *const TOKEN_PRIVILEGES,
        buffer_len: DWORD,
        previous: *mut TOKEN_PRIVILEGES,
        return_len: *mut DWORD,
    ) -> BOOL;
    pub fn GetTokenInformation(
        token: HANDLE,
        class: UINT,
        info: *mut c_void,
        len: DWORD,
        return_len: *mut DWORD,
    ) -> BOOL;
}

// NT information queries
#[link(name = "ntdll")]
extern "system" {
    pub fn NtQuerySystemInformation(
        class: INT,
        buffer: *mut c_void,
        len: ULONG,
        return_len: *mut ULONG,
    ) -> NTSTATUS;
    pub fn NtSetSystemInformation(class: INT, buffer: *mut c_void, len: ULONG) -> NTSTATUS;
    pub fn RtlGetVersion(info: *mut RTL_OSVERSIONINFOW) -> NTSTATUS;
}

#[repr(C)]
pub struct RTL_OSVERSIONINFOW {
    pub dw_os_version_info_size: ULONG,
    pub dw_major_version: ULONG,
    pub dw_minor_version: ULONG,
    pub dw_build_number: ULONG,
    pub dw_platform_id: ULONG,
    pub sz_c_sd_version: [WCHAR; 128],
}

pub const SYSTEM_BASIC_INFORMATION_CLASS: INT = 0;
pub const SYSTEM_PERFORMANCE_INFORMATION_CLASS: INT = 2;
pub const SYSTEM_PAGEFILE_INFORMATION_CLASS: INT = 18;
pub const SYSTEM_FILECACHE_INFORMATION_CLASS: INT = 21;
pub const SYSTEM_MEMORY_LIST_INFORMATION_CLASS: INT = 80;
pub const SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION_CLASS: INT = 130;
pub const SYSTEM_REGISTRY_RECONCILIATION_INFORMATION_CLASS: INT = 155;

pub const MEMORY_EMPTY_WORKING_SETS: u32 = 2;
pub const MEMORY_FLUSH_MODIFIED_LIST: u32 = 3;
pub const MEMORY_PURGE_STANDBY_LIST: u32 = 4;
pub const MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST: u32 = 5;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

pub const RDW_INVALIDATE: UINT = 0x0001;
pub const RDW_ALLCHILDREN: UINT = 0x0080;
pub const RDW_UPDATENOW: UINT = 0x0100;

pub const WM_NULL: UINT = 0x0000;
pub const WM_SETFONT: UINT = 0x0030;
pub const WM_CREATE: UINT = 0x0001;
pub const WM_DESTROY: UINT = 0x0002;
pub const WM_SIZE: UINT = 0x0005;
pub const WM_COMMAND: UINT = 0x0111;
pub const WM_TIMER: UINT = 0x0113;
pub const WM_INITDIALOG: UINT = 0x0110;
pub const WM_PAINT: UINT = 0x000F;
pub const WM_ERASEBKGND: UINT = 0x0014;
pub const WM_CTLCOLORBTN: UINT = 0x0135;
pub const WM_CTLCOLORSTATIC: UINT = 0x0138;
pub const WM_HOTKEY: UINT = 0x0312;
pub const WM_SHOWWINDOW: UINT = 0x0018;
pub const WM_NOTIFY: UINT = 0x004E;
pub const WM_DPICHANGED: UINT = 0x02E0;
pub const WM_CLOSE: UINT = 0x0010;
pub const WM_KEYDOWN: UINT = 0x0100;
pub const WM_CHAR: UINT = 0x0102;
pub const WM_LBUTTONDOWN: UINT = 0x0201;
pub const WM_LBUTTONUP: UINT = 0x0202;
pub const WM_MBUTTONDOWN: UINT = 0x0207;
pub const WM_RBUTTONUP: UINT = 0x0205;
pub const WM_CONTEXTMENU: UINT = 0x007B;
pub const WM_MOUSEMOVE: UINT = 0x0200;
pub const WM_USER: UINT = 0x0400;
pub const WM_APP: UINT = 0x8000;

pub const RM_INITIALIZE: UINT = WM_APP + 1;
pub const RM_INITIALIZE_POST: UINT = WM_APP + 2;
pub const RM_TASKBARCREATED: UINT = WM_APP + 3;
pub const RM_LOCALIZE: UINT = WM_APP + 4;
pub const RM_TRAYICON: UINT = WM_APP + 5;
pub const RM_CLEANUP_RESULT: UINT = WM_APP + 51;
pub const RM_CLEANUP_PROGRESS: UINT = WM_APP + 52;

pub const BN_CLICKED: UINT = 0;
pub const BCN_DROPDOWN: UINT = 0xFFFFFB08; // BCN_FIRST + 2
pub const NM_CUSTOMDRAW: UINT = (-12i32) as UINT;
pub const NM_DBLCLK: UINT = (-3i32) as UINT;
pub const LVN_ITEMCHANGED: UINT = (-101i32) as UINT;

pub const CDDS_PREPAINT: DWORD = 0x00000001;
pub const CDDS_POSTPAINT: DWORD = 0x00000002;
pub const CDDS_ITEMPREPAINT: DWORD = 0x00010001;
pub const CDRF_DODEFAULT: LRESULT = 0;
pub const CDRF_NOTIFYPOSTPAINT: LRESULT = 0x00000010;
pub const CDRF_NOTIFYITEMDRAW: LRESULT = 0x00000020;
pub const CDRF_NEWFONT: LRESULT = 0x00000002;

pub const LVM_SETEXTENDEDLISTVIEWSTYLE: UINT = WM_USER + 54;
pub const LVM_GETEXTENDEDLISTVIEWSTYLE: UINT = WM_USER + 55;
pub const LVM_INSERTCOLUMNW: UINT = WM_USER + 97;
pub const LVM_SETCOLUMNWIDTH: UINT = WM_USER + 33;
pub const LVM_INSERTITEMW: UINT = WM_USER + 77;
pub const LVM_SETITEMW: UINT = WM_USER + 76;
pub const LVM_GETITEMCOUNT: UINT = WM_USER + 4;
pub const LVM_SETITEMSTATE: UINT = WM_USER + 43;
pub const LVM_DELETEALLITEMS: UINT = WM_USER + 9;
pub const LVM_DELETECOLUMN: UINT = WM_USER + 28;
pub const LVM_GETITEMW: UINT = WM_USER + 75;
pub const LVM_REDRAWITEMS: UINT = WM_USER + 85;

pub const LVCF_FMT: UINT = 0x0001;
pub const LVCF_WIDTH: UINT = 0x0002;
pub const LVCF_TEXT: UINT = 0x0004;
pub const LVIF_TEXT: UINT = 0x0001;
pub const LVIF_PARAM: UINT = 0x0004;
pub const LVIF_STATE: UINT = 0x0008;
pub const LVIS_STATEIMAGEMASK: UINT = 0xF000;

pub const LVCFMT_LEFT: i32 = 0;
pub const LVCFMT_RIGHT: i32 = 1;

pub const LVS_EX_CHECKBOXES: DWORD = 0x00000004;
pub const LVS_EX_FULLROWSELECT: DWORD = 0x00000020;
pub const LVS_EX_INFOTIP: DWORD = 0x00000400;
pub const LVS_EX_LABELTIP: DWORD = 0x00004000;
pub const LVS_EX_DOUBLEBUFFER: DWORD = 0x00010000;

pub const WS_BORDER: DWORD = 0x00800000;
pub const WS_CAPTION: DWORD = 0x00C00000;
pub const WS_CHILD: DWORD = 0x40000000;
pub const WS_CLIPCHILDREN: DWORD = 0x02000000;
pub const WS_GROUP: DWORD = 0x00020000;
pub const WS_MAXIMIZEBOX: DWORD = 0x00010000;
pub const WS_MINIMIZEBOX: DWORD = 0x00020000;
pub const WS_POPUP: DWORD = 0x80000000;
pub const WS_POPUPWINDOW: DWORD = WS_POPUP | WS_BORDER;
pub const WS_SYSMENU: DWORD = 0x00080000;
pub const WS_TABSTOP: DWORD = 0x00010000;
pub const WS_VISIBLE: DWORD = 0x10000000;
pub const WS_VSCROLL: DWORD = 0x00200000;
pub const WS_EX_CONTROLPARENT: DWORD = 0x00010000;
pub const WS_EX_TOPMOST: DWORD = 0x00000008;
pub const WS_EX_CLIENTEDGE: DWORD = 0x00000200;

pub const SW_HIDE: INT = 0;
pub const SW_SHOW: INT = 5;
pub const SW_SHOWNORMAL: INT = 1;
pub const SW_MINIMIZE: INT = 6;
pub const SW_RESTORE: INT = 9;
pub const SWP_NOMOVE: UINT = 0x0002;
pub const SWP_NOSIZE: UINT = 0x0001;
pub const SWP_NOZORDER: UINT = 0x0004;
pub const SWP_SHOWWINDOW: UINT = 0x0040;

pub const HWND_TOPMOST: HWND = (-1isize) as HWND;
pub const HWND_NOTOPMOST: HWND = (-2isize) as HWND;

pub const MF_BYCOMMAND: UINT = 0x0000;
pub const MF_BYPOSITION: UINT = 0x0400;
pub const MF_CHECKED: UINT = 0x0008;
pub const MF_UNCHECKED: UINT = 0x0000;
pub const MF_DISABLED: UINT = 0x0002;
pub const MF_ENABLED: UINT = 0x0000;
pub const MF_STRING: UINT = 0x0000;
pub const MF_SEPARATOR: UINT = 0x0800;
pub const MF_POPUP: UINT = 0x0010;
pub const TPM_LEFTALIGN: UINT = 0x0000;
pub const TPM_RETURNCMD: UINT = 0x0100;

pub const MB_OK: UINT = 0x00000000;
pub const MB_ICONINFORMATION: UINT = 0x00000040;
pub const MB_ICONWARNING: UINT = 0x00000030;
pub const MB_ICONSTOP: UINT = 0x00000010;
pub const MB_ICONQUESTION: UINT = 0x00000020;
pub const MB_YESNO: UINT = 0x00000004;
pub const IDYES: INT = 6;
pub const IDNO: INT = 7;

pub const NIIF_NONE: DWORD = 0x00000000;
pub const NIIF_INFO: DWORD = 0x00000001;
pub const NIIF_WARNING: DWORD = 0x00000002;
pub const NIIF_ERROR: DWORD = 0x00000003;
pub const NIIF_NOSOUND: DWORD = 0x00000010;
pub const NIM_ADD: DWORD = 0x00000000;
pub const NIM_MODIFY: DWORD = 0x00000001;
pub const NIM_DELETE: DWORD = 0x00000002;
pub const NIF_MESSAGE: UINT = 0x00000001;
pub const NIF_ICON: UINT = 0x00000002;
pub const NIF_TIP: UINT = 0x00000004;
pub const NIF_INFO: UINT = 0x00000010;
pub const NIN_KEYSELECT: u16 = 1;

pub const TRANSPARENT: INT = 1;
pub const OPAQUE: INT = 2;
pub const DT_LEFT: UINT = 0x00000000;
pub const DT_RIGHT: UINT = 0x00000002;
pub const DT_VCENTER: UINT = 0x00000004;
pub const DT_CENTER: UINT = 0x00000001;
pub const DT_SINGLELINE: UINT = 0x00000020;
pub const DT_NOCLIP: UINT = 0x00000100;
pub const DT_NOPREFIX: UINT = 0x00000800;
pub const DT_WORDBREAK: UINT = 0x00000010;

pub const SRCCOPY: DWORD = 0x00CC0020;

pub const DC_BRUSH: INT = 18;
pub const DC_PEN: INT = 19;
pub const COLOR_GRAYTEXT: INT = 17;
pub const COLOR_BTNTEXT: INT = 18;
pub const COLOR_WINDOW: INT = 5;
pub const COLOR_WINDOWTEXT: INT = 8;
pub const IDI_APPLICATION: *const WCHAR = 32512usize as *const WCHAR;
pub const IDC_ARROW: *const WCHAR = 32512usize as *const WCHAR;
pub const IDC_WAIT: *const WCHAR = 32514usize as *const WCHAR;

pub const VK_F1: UINT = 0x70;
pub const VK_F2: UINT = 0x71;
pub const VK_F4: UINT = 0x73;
pub const VK_CONTROL: UINT = 0x11;
pub const VK_MENU: UINT = 0x12;
pub const VK_SHIFT: UINT = 0x10;
pub const HOTKEYF_ALT: u8 = 0x04;
pub const HOTKEYF_CONTROL: u8 = 0x02;
pub const HOTKEYF_SHIFT: u8 = 0x01;
pub const MOD_ALT: UINT = 0x0001;
pub const MOD_CONTROL: UINT = 0x0002;
pub const MOD_SHIFT: UINT = 0x0004;

pub const GENERIC_WRITE: DWORD = 0x40000000;
pub const FILE_SHARE_READ: DWORD = 0x00000001;
pub const FILE_SHARE_WRITE: DWORD = 0x00000002;
pub const OPEN_EXISTING: DWORD = 3;
pub const FILE_ATTRIBUTE_NORMAL: DWORD = 0x00000080;
pub const DRIVE_FIXED: UINT = 3;
pub const ERROR_NO_MORE_FILES: DWORD = 18;
pub const ERROR_SUCCESS: DWORD = 0;

pub const HKEY_CURRENT_USER: HANDLE = 0x80000001usize as HANDLE;
pub const KEY_READ: DWORD = 0x20019;
pub const KEY_WRITE: DWORD = 0x20006;
pub const REG_SZ: DWORD = 1;

pub const TOKEN_ADJUST_PRIVILEGES: DWORD = 0x0020;
pub const TOKEN_QUERY: DWORD = 0x0008;
pub const SE_PRIVILEGE_ENABLED: DWORD = 0x00000002;
pub const TOKEN_ELEVATION: UINT = 20;

pub const SM_CXSMICON: INT = 49;
pub const SM_CYSMICON: INT = 50;
pub const FW_NORMAL: LONG = 400;
pub const DEFAULT_CHARSET: u8 = 1;
pub const CLEARTYPE_QUALITY: u8 = 5;
pub const NONANTIALIASED_QUALITY: u8 = 3;

pub const ICC_LISTVIEW_CLASSES: DWORD = 0x00000001;
pub const ICC_UPDOWN_CLASS: DWORD = 0x00000010;
pub const ICC_HOTKEY_CLASS: DWORD = 0x00000040;
pub const ICC_TAB_CLASSES: DWORD = 0x00000008;

pub const fn make_colorref(r: u8, g: u8, b: u8) -> COLORREF {
    (r as COLORREF) | ((g as COLORREF) << 8) | ((b as COLORREF) << 16)
}

pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    make_colorref(r, g, b)
}

pub fn index_to_state(index: u32) -> u32 {
    index << 12
}

// ---------------------------------------------------------------------------
// Common dialogs and DPI
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct CHOOSECOLORW {
    pub l_struct_size: DWORD,
    pub hwnd_owner: HWND,
    pub h_instance: HINSTANCE,
    pub rgb_result: COLORREF,
    pub lp_cust_colors: *mut COLORREF,
    pub flags: DWORD,
    pub cust_data: LPARAM,
    pub lp_hook: Option<unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> isize>,
    pub lp_template: *const WCHAR,
}

#[repr(C)]
pub struct CHOOSEFONTW {
    pub l_struct_size: DWORD,
    pub hwnd_owner: HWND,
    pub h_dc: HDC,
    pub lp_log_font: *mut LOGFONTW,
    pub point_size: INT,
    pub flags: DWORD,
    pub rgb_colors: COLORREF,
    pub cust_data: LPARAM,
    pub lp_hook: Option<unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> isize>,
    pub h_instance: HINSTANCE,
    pub lp_template_name: *const WCHAR,
    pub style: *mut WCHAR,
    pub font_type: u16,
    pub padding: u16,
    pub min_size: INT,
    pub max_size: INT,
}

pub const CC_RGBINIT: DWORD = 0x00000001;
pub const CC_FULLOPEN: DWORD = 0x00000002;
pub const CF_INITTOLOGFONTSTRUCT: DWORD = 0x00000040;
pub const CF_FORCEFONTEXIST: DWORD = 0x00000200;
pub const CF_SCREENFONTS: DWORD = 0x00000001;

#[link(name = "comdlg32")]
extern "system" {
    pub fn ChooseColorW(cc: *mut CHOOSECOLORW) -> BOOL;
    pub fn ChooseFontW(cf: *mut CHOOSEFONTW) -> BOOL;
}

#[link(name = "user32")]
extern "system" {
    pub fn SetProcessDpiAwarenessContext(context: isize) -> BOOL;
    pub fn GetDpiForWindow(hwnd: HWND) -> UINT;
    pub fn GetDpiForSystem() -> UINT;
    pub fn SystemParametersInfoW(
        action: UINT,
        param: UINT,
        value: *mut c_void,
        update: UINT,
    ) -> BOOL;
}

pub const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

// Tab control messages
pub const TCM_INSERTITEMW: UINT = WM_USER + 7;
pub const TCM_SETCURSEL: UINT = WM_USER + 12;
pub const TCM_GETCURSEL: UINT = WM_USER + 11;

#[repr(C)]
pub struct TCITEMW {
    pub mask: UINT,
    pub dw_state: DWORD,
    pub psz_text: *mut WCHAR,
    pub cch_text_max: INT,
    pub i_image: INT,
    pub l_param: LPARAM,
}

#[repr(C)]
pub struct ACCENT_POLICY {
    pub accent_state: INT,
    pub accent_flags: u32,
    pub gradient_color: u32,
    pub animation_color: u32,
}

#[repr(C)]
pub struct WINCOMPATTRDATA {
    pub attribute: INT,
    pub data: *const c_void,
    pub size_of_data: usize,
}

#[link(name = "user32")]
extern "system" {
    pub fn SetWindowCompositionAttribute(hwnd: HWND, data: *const WINCOMPATTRDATA) -> BOOL;
}

pub const WCA_ACCENT_POLICY: INT = 19;
pub const ACCENT_ENABLE_TRANSPARENTGRADIENT: INT = 2;
pub const ACCENT_ENABLE_BLURBEHIND: INT = 3;

pub const LVM_INSERTGROUP: UINT = WM_USER + 145;
pub const LVGF_HEADER: UINT = 0x00000001;
pub const LVGF_STATE: UINT = 0x00000004;
pub const LVGF_GROUPID: UINT = 0x00000010;
pub const LVGS_COLLAPSIBLE: UINT = 0x00000008;

pub const LVM_SETBKCOLOR: UINT = WM_USER + 1;
pub const LVM_SETTEXTCOLOR: UINT = WM_USER + 36;
pub const LVM_SETTEXTBKCOLOR: UINT = WM_USER + 38;
pub const CDDS_ITEMPOSTPAINT: DWORD = 0x00010002;
pub const PS_SOLID: INT = 0;

pub const TCIF_TEXT: UINT = 0x0001;
pub const TCIF_PARAM: UINT = 0x0008;
pub const TCN_FIRST: UINT = 0xFFFFFDDA;
pub const TCN_SELCHANGE: UINT = TCN_FIRST - 1;

pub const CB_ADDSTRING: UINT = 0x0143;
pub const CB_RESETCONTENT: UINT = 0x0142;
pub const CB_GETCURSEL: UINT = 0x0147;
pub const CB_SETCURSEL: UINT = 0x014E;
pub const CB_GETLBTEXT: UINT = 0x0148;
pub const CBN_SELCHANGE: UINT = 1;

pub const UDM_SETRANGE32: UINT = WM_USER + 111;
pub const UDM_SETPOS32: UINT = WM_USER + 113;
pub const UDM_GETPOS32: UINT = WM_USER + 114;

pub const EN_CHANGE: UINT = 0x0300;

pub const HKM_GETHOTKEY: UINT = WM_USER + 2;
pub const HKM_SETHOTKEY: UINT = WM_USER + 1;

#[repr(C)]
pub struct MouseTracking {
    pub size: DWORD,
    pub flags: DWORD,
    pub hwnd: HWND,
    pub time: DWORD,
}
#[link(name = "user32")]
extern "system" {
    pub fn TrackMouseEvent(event: *mut MouseTracking) -> BOOL;
}
#[link(name = "kernel32")]
extern "system" {
    pub fn LoadLibraryExW(name: *const u16, file: HANDLE, flags: DWORD) -> HANDLE;
    pub fn GetProcAddress(module: HANDLE, name: *const u8) -> *mut c_void;
}
#[test]
#[cfg(target_pointer_width = "64")]
fn common_dialog_layout() {
    assert_eq!(std::mem::size_of::<CHOOSECOLORW>(), 72);
    assert_eq!(std::mem::size_of::<CHOOSEFONTW>(), 104);
}

#[link(name = "user32")]
extern "system" {
    pub fn CreateIconFromResourceEx(
        bits: *mut u8,
        len: u32,
        icon: i32,
        version: u32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> HICON;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetSystemDirectoryW(buf: *mut u16, size: u32) -> u32;
}
#[link(name = "user32")]
extern "system" {
    pub fn LoadIconW(instance: HINSTANCE, id: *const WCHAR) -> HICON;
}
