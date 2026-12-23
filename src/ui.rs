//! Custom-drawn dark Win32 UI for Mem Reduct (Rust port).
//!
//! The main window and settings dialog are painted with GDI from a single
//! token palette (`style.rs`), so there is no dependency on common-control
//! list views or tab controls and no blank/clipped controls. All values are
//! cached by the 1-second timer; painting never performs NT queries.

use std::cell::RefCell;

use crate::cleanup;
use crate::config;
use crate::ids;
use crate::locale;
use crate::meminfo::{self, MemoryInfo};
use crate::style::{self, Palette, DARK};
use crate::tray::{self, TrayState};
use crate::util::{self, CleanupSource};
use crate::win32::{self, HBITMAP, HDC, HFONT, HMENU, HWND, RECT};

thread_local! {
    static STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
    static CONFIRM: RefCell<ConfirmState> = RefCell::new(ConfirmState::default());
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Zone {
    Clean,
    Settings,
    Accent(usize),
    Menu,
    CleanArrow,
    Tab(usize),
    Control(i32),
    Color(usize),
    Font,
    Language,
    Combo(i32, i32),  // id, delta
    Number(i32, i32), // id, delta
    Reset,
    Close,
}

struct Progress {
    done: u32,
    total: u32,
    mask: u32,
}

struct AppState {
    hwnd: HWND,
    dpi: u32,
    tray: TrayState,
    info: MemoryInfo,
    fonts: [HFONT; 4], // 9 regular, 9 bold, 11 bold, 8 regular
    mem_dc: HDC,
    mem_bitmap: HBITMAP,
    mem_size: (i32, i32),
    hover: Option<Zone>,
    pressed: Option<Zone>,
    progress: Option<Progress>,
    last_observed: u64,
    last_duration: u64,
    summary: Option<(u32, u32, u32)>,
    settings_hwnd: HWND,
    page: usize,
    controls: Vec<Ctrl>,
    editing: Option<i32>,
    edit_buffer: String,
    capturing_hotkey: bool,
    last_tip: String,
    tip_tick: u64,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            hwnd: std::ptr::null_mut(),
            dpi: 96,
            tray: TrayState::default(),
            info: MemoryInfo::default(),
            fonts: [std::ptr::null_mut(); 4],
            mem_dc: std::ptr::null_mut(),
            mem_bitmap: std::ptr::null_mut(),
            mem_size: (0, 0),
            hover: None,
            pressed: None,
            progress: None,
            last_observed: 0,
            last_duration: 0,
            summary: None,
            settings_hwnd: std::ptr::null_mut(),
            page: 0,
            controls: Vec::new(),
            editing: None,
            edit_buffer: String::new(),
            capturing_hotkey: false,
            last_tip: String::new(),
            tip_tick: 0,
        }
    }
}

impl AppState {
    fn destroy_gdi(&mut self) {
        for font in self.fonts {
            if !font.is_null() {
                unsafe { win32::DeleteObject(font) };
            }
        }
        if !self.mem_bitmap.is_null() {
            unsafe { win32::DeleteObject(self.mem_bitmap) };
        }
        if !self.mem_dc.is_null() {
            unsafe { win32::DeleteDC(self.mem_dc) };
        }
        self.fonts = [std::ptr::null_mut(); 4];
        self.mem_bitmap = std::ptr::null_mut();
        self.mem_dc = std::ptr::null_mut();
        self.mem_size = (0, 0);
    }

    fn palette(&self) -> Palette {
        style::palette()
    }

    fn ensure_buffer(&mut self, width: i32, height: i32) {
        if self.mem_size.0 >= width
            && self.mem_size.1 >= height
            && !self.mem_dc.is_null()
            && !self.mem_bitmap.is_null()
        {
            return;
        }
        if !self.mem_bitmap.is_null() {
            unsafe { win32::DeleteObject(self.mem_bitmap) };
        }
        if self.mem_dc.is_null() {
            let screen = unsafe { win32::GetDC(std::ptr::null_mut()) };
            self.mem_dc = unsafe { win32::CreateCompatibleDC(screen) };
            unsafe { win32::ReleaseDC(std::ptr::null_mut(), screen) };
        }
        self.mem_bitmap = unsafe {
            let screen = win32::GetDC(std::ptr::null_mut());
            let bmp = win32::CreateCompatibleBitmap(screen, width, height);
            win32::ReleaseDC(std::ptr::null_mut(), screen);
            bmp
        };
        self.mem_size = (width, height);
    }
}

#[derive(Default)]
struct ConfirmState {
    result: bool,
    dont_ask: bool,
    message: String,
    caption: String,
    key: String,
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

pub fn is_elevated() -> bool {
    static ELEVATED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ELEVATED.get_or_init(query_elevation)
}
fn query_elevation() -> bool {
    let mut token = std::ptr::null_mut();
    let process = unsafe { win32::GetCurrentProcess() };
    if unsafe { win32::OpenProcessToken(process, win32::TOKEN_QUERY, &mut token) } == win32::FALSE {
        return false;
    }
    let mut elevation: u32 = 0;
    let mut len = 0u32;
    let ok = unsafe {
        win32::GetTokenInformation(
            token,
            win32::TOKEN_ELEVATION,
            &mut elevation as *mut _ as *mut std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
            &mut len,
        )
    };
    unsafe { win32::CloseHandle(token) };
    ok != win32::FALSE && elevation != 0
}

pub fn set_privileges() {
    let mut token = std::ptr::null_mut();
    let process = unsafe { win32::GetCurrentProcess() };
    if unsafe {
        win32::OpenProcessToken(
            process,
            win32::TOKEN_ADJUST_PRIVILEGES | win32::TOKEN_QUERY,
            &mut token,
        )
    } == win32::FALSE
    {
        return;
    }
    for name in [
        "SeProfileSingleProcessPrivilege",
        "SeIncreaseQuotaPrivilege",
    ] {
        let mut luid = win32::LUID::default();
        let name_w = win32::wide(name);
        if unsafe { win32::LookupPrivilegeValueW(std::ptr::null(), name_w.as_ptr(), &mut luid) }
            == win32::FALSE
        {
            continue;
        }
        let privileges = win32::TOKEN_PRIVILEGES {
            privilege_count: 1,
            privileges: [
                win32::LUID_AND_ATTRIBUTES {
                    luid,
                    attributes: win32::SE_PRIVILEGE_ENABLED,
                },
                win32::LUID_AND_ATTRIBUTES::default(),
            ],
        };
        unsafe {
            win32::AdjustTokenPrivileges(
                token,
                win32::FALSE,
                &privileges,
                std::mem::size_of::<win32::TOKEN_PRIVILEGES>() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
    }
    unsafe { win32::CloseHandle(token) };
}

fn message_box(hwnd: HWND, text: &str, caption: &str, flags: u32) -> i32 {
    let t = win32::wide(text);
    let c = win32::wide(caption);
    unsafe { win32::MessageBoxW(hwnd, t.as_ptr(), c.as_ptr(), flags) }
}

fn web_open(url: &str) {
    let open = win32::wide("open");
    let file = win32::wide(url);
    unsafe {
        win32::ShellExecuteW(
            std::ptr::null_mut(),
            open.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            win32::SW_SHOWNORMAL,
        );
    }
}

pub fn request_admin(hwnd: HWND, option: &str) -> bool {
    let exe = util::exe_path_wide();
    let portable = if std::env::args_os().any(|a| a.eq_ignore_ascii_case("-portable")) {
        "-portable "
    } else {
        ""
    };
    let params = win32::wide(&format!("{portable}{option}"));
    let cmdline = params.as_ptr();
    let runas = win32::wide("runas");
    let dir = util::exe_dir_wide();
    let result = unsafe {
        win32::ShellExecuteW(
            hwnd,
            runas.as_ptr(),
            exe.as_ptr(),
            cmdline,
            dir.as_ptr(),
            win32::SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        if !hwnd.is_null() {
            unsafe { win32::DestroyWindow(hwnd) };
        }
        true
    } else {
        false
    }
}

fn hotkey_init(hwnd: HWND) {
    unsafe { win32::UnregisterHotKey(hwnd, ids::UID as i32) };
    if !config::get_bool("HotkeyCleanEnable", false) || !is_elevated() {
        return;
    }
    let hotkey = config::get_long(
        "HotkeyClean",
        util::make_word(win32::VK_F1 as u8, win32::HOTKEYF_CONTROL) as i64,
    ) as u16;
    if hotkey == 0 {
        return;
    }
    let high = util::hi_byte(hotkey);
    let modifiers = ((high & win32::HOTKEYF_CONTROL)
        | ((high & win32::HOTKEYF_ALT) >> 2)
        | ((high & win32::HOTKEYF_SHIFT) << 2)) as u32;
    unsafe {
        win32::RegisterHotKey(
            hwnd,
            ids::UID as i32,
            modifiers,
            util::lo_byte(hotkey) as u32,
        );
    }
}

fn region_menu_items() -> [(i32, u32, u32); 8] {
    [
        (
            ids::IDM_WORKINGSET_CHK,
            ids::REDUCT_WORKINGSET,
            ids::IDS_MEMREGION_WORKINGSET,
        ),
        (
            ids::IDM_SYSTEMFILECACHE_CHK,
            ids::REDUCT_SYSTEMFILECACHE,
            ids::IDS_MEMREGION_SYSTEMFILECACHE,
        ),
        (
            ids::IDM_MODIFIEDFILECACHE_CHK,
            ids::REDUCT_MODIFIEDFILECACHE,
            ids::IDS_MEMREGION_MODIFIEDFILECACHE,
        ),
        (
            ids::IDM_STANDBYLISTPRIORITY0_CHK,
            ids::REDUCT_STANDBYPRIORITY0LIST,
            ids::IDS_MEMREGION_STANDBYLISTPRIORITY0,
        ),
        (
            ids::IDM_STANDBYLIST_CHK,
            ids::REDUCT_STANDBYLIST,
            ids::IDS_MEMREGION_STANDBYLIST,
        ),
        (
            ids::IDM_MODIFIEDLIST_CHK,
            ids::REDUCT_MODIFIEDLIST,
            ids::IDS_MEMREGION_MODIFIEDLIST,
        ),
        (
            ids::IDM_REGISTRYCACHE_CHK,
            ids::REDUCT_REGISTRYCACHE,
            ids::IDS_MEMREGION_REGISTRYCACHE,
        ),
        (
            ids::IDM_COMBINEMEMORYLISTS_CHK,
            ids::REDUCT_COMBINEMEMORYLISTS,
            ids::IDS_MEMREGION_COMBINEMEMORYLISTS,
        ),
    ]
}

fn region_label(bit: u32) -> String {
    let (_, _, id) = region_menu_items()
        .iter()
        .find(|(_, b, _)| *b == bit)
        .copied()
        .unwrap_or((0, 0, 0));
    let mut label = locale::get_string(id);
    if bit == ids::REDUCT_MODIFIEDLIST || bit == ids::REDUCT_STANDBYLIST {
        label.push('*');
    } else if bit == ids::REDUCT_REGISTRYCACHE {
        label.push_str(" (win8.1+)");
    } else if bit == ids::REDUCT_COMBINEMEMORYLISTS {
        label.push_str(" (win10+)");
    }
    label
}

fn append_menu(menu: HMENU, flags: u32, id: i32, text: impl AsRef<str>) {
    let value = win32::wide(text.as_ref());
    unsafe { win32::AppendMenuW(menu, flags, id as usize, value.as_ptr()) };
}

fn append_popup(menu: HMENU, submenu: HMENU, text: impl AsRef<str>) {
    let value = win32::wide(text.as_ref());
    unsafe {
        win32::AppendMenuW(
            menu,
            win32::MF_POPUP | win32::MF_STRING,
            submenu as usize,
            value.as_ptr(),
        )
    };
}

fn checked_menu(menu: HMENU, id: i32, checked: bool) {
    if menu.is_null() {
        return;
    }
    let flags = if checked {
        win32::MF_CHECKED
    } else {
        win32::MF_UNCHECKED
    };
    unsafe { win32::CheckMenuItem(menu, id as u32, win32::MF_BYCOMMAND | flags) };
}

fn enable_menu(menu: HMENU, id: i32, enabled: bool) {
    let flags = if enabled {
        win32::MF_ENABLED
    } else {
        win32::MF_DISABLED
    };
    unsafe { win32::EnableMenuItem(menu, id as u32, win32::MF_BYCOMMAND | flags) };
}

fn populate_languages(menu: HMENU) {
    let current = locale::current_language();
    for (i, name) in locale::languages().iter().enumerate() {
        let id = ids::IDX_LANGUAGE + i as i32;
        append_menu(menu, win32::MF_STRING, id, name);
        if *name == current {
            checked_menu(menu, id, true);
        }
    }
}
fn choose_language(idx: usize) {
    if let Some(name) = locale::languages().get(idx) {
        locale::store_language(name);
        locale::reload(name);
        invalidate_main();
        STATE.with(|c| {
            if let Some(s) = c.borrow_mut().as_mut() {
                s.controls.clear();
                if !s.settings_hwnd.is_null() {
                    unsafe {
                        win32::InvalidateRect(s.settings_hwnd, std::ptr::null(), 0);
                    }
                }
            }
        });
    }
}
fn create_main_menu() -> HMENU {
    unsafe {
        let menu = win32::CreatePopupMenu();
        let file = win32::CreatePopupMenu();
        let view = win32::CreatePopupMenu();
        let settings = win32::CreatePopupMenu();
        let help = win32::CreatePopupMenu();
        let language = win32::CreatePopupMenu();

        append_menu(
            file,
            win32::MF_STRING,
            ids::IDM_SETTINGS,
            locale::get_string(ids::IDS_SETTINGS),
        );
        append_menu(file, win32::MF_SEPARATOR, 0, "");
        append_menu(
            file,
            win32::MF_STRING,
            ids::IDM_EXIT,
            locale::get_string(ids::IDS_EXIT),
        );

        append_menu(
            view,
            win32::MF_STRING,
            ids::IDM_ALWAYSONTOP_CHK,
            locale::get_string(ids::IDS_ALWAYSONTOP_CHK),
        );
        append_menu(
            view,
            win32::MF_STRING,
            ids::IDM_USEDARKTHEME,
            locale::get_string(ids::IDS_USEDARKTHEME),
        );
        append_menu(
            view,
            win32::MF_STRING,
            ids::IDM_REDUCTCONFIRMATION_CHK,
            locale::get_string(ids::IDS_REDUCTCONFIRMATION_CHK),
        );
        append_menu(view, win32::MF_SEPARATOR, 0, "");
        append_popup(view, language, locale::get_string(ids::IDS_LANGUAGE));

        append_menu(
            settings,
            win32::MF_STRING,
            ids::IDM_LOADONSTARTUP_CHK,
            locale::get_string(ids::IDS_LOADONSTARTUP_CHK),
        );
        append_menu(
            settings,
            win32::MF_STRING,
            ids::IDM_STARTMINIMIZED_CHK,
            locale::get_string(ids::IDS_STARTMINIMIZED_CHK),
        );
        append_menu(
            settings,
            win32::MF_STRING,
            ids::IDM_SKIPUACWARNING_CHK,
            locale::get_string(ids::IDS_SKIPUACWARNING_CHK),
        );
        append_menu(
            settings,
            win32::MF_STRING,
            ids::IDM_AUTO_UPDATE,
            locale::get_string(ids::IDS_CHECKUPDATES_CHK),
        );

        append_menu(
            help,
            win32::MF_STRING,
            ids::IDM_CHECKUPDATES,
            locale::get_string(ids::IDS_CHECKUPDATES),
        );
        append_menu(
            help,
            win32::MF_STRING,
            ids::IDM_ABOUT,
            locale::get_string(ids::IDS_ABOUT),
        );

        append_popup(menu, file, locale::get_string(ids::IDS_FILE));
        append_popup(menu, view, locale::get_string(ids::IDS_VIEW));
        append_popup(menu, settings, locale::get_string(ids::IDS_SETTINGS));
        append_popup(menu, help, locale::get_string(ids::IDS_HELP));

        populate_languages(language);
        checked_menu(
            menu,
            ids::IDM_ALWAYSONTOP_CHK,
            config::get_bool("AlwaysOnTop", false),
        );
        checked_menu(
            menu,
            ids::IDM_USEDARKTHEME,
            config::get_bool("UseDarkTheme", true),
        );
        checked_menu(
            menu,
            ids::IDM_REDUCTCONFIRMATION_CHK,
            config::get_bool("IsShowReductConfirmation", true),
        );
        checked_menu(
            menu,
            ids::IDM_LOADONSTARTUP_CHK,
            crate::system::autorun_enabled(),
        );
        checked_menu(
            menu,
            ids::IDM_STARTMINIMIZED_CHK,
            config::get_bool("IsStartMinimized", false),
        );
        checked_menu(
            menu,
            ids::IDM_SKIPUACWARNING_CHK,
            config::get_bool("ElevateOnStart", false),
        );
        checked_menu(
            menu,
            ids::IDM_AUTO_UPDATE,
            config::get_bool("CheckUpdates", false),
        );
        menu
    }
}

fn create_tray_menu() -> HMENU {
    unsafe {
        let menu = win32::CreatePopupMenu();
        append_menu(
            menu,
            win32::MF_STRING,
            ids::IDM_TRAY_SHOW,
            locale::get_string(ids::IDS_TRAY_SHOW),
        );
        append_menu(menu, win32::MF_SEPARATOR, 0, "");
        append_menu(
            menu,
            win32::MF_STRING,
            ids::IDM_TRAY_CLEAN,
            format!("{}...", locale::get_string(ids::IDS_CLEAN)),
        );
        append_menu(menu, win32::MF_SEPARATOR, 0, "");

        let region = win32::CreatePopupMenu();
        let mask = config::mask();
        for (id, bit, _) in region_menu_items() {
            append_menu(region, win32::MF_STRING, id, region_label(bit));
            checked_menu(region, id, (mask & bit) == bit);
            if !is_elevated() {
                enable_menu(region, id, false);
            }
        }
        append_popup(menu, region, locale::get_string(ids::IDS_TRAY_POPUP_1));

        let limits = win32::CreatePopupMenu();
        append_menu(
            limits,
            win32::MF_STRING,
            ids::IDM_TRAY_DISABLE_LIMIT,
            locale::get_string(ids::IDS_TRAY_DISABLE),
        );
        for (i, value) in util::generate_array(config::limit_value(), 99, 13)
            .iter()
            .enumerate()
            .filter(|(_, v)| **v != 0)
        {
            append_menu(
                limits,
                win32::MF_STRING,
                ids::IDX_TRAY_POPUP_1 + i as i32,
                format!("{value}%"),
            );
            if config::limit_value() == *value {
                checked_menu(limits, ids::IDX_TRAY_POPUP_1 + i as i32, true);
            }
        }
        if !config::get_bool("AutoreductEnable", false) {
            checked_menu(limits, ids::IDM_TRAY_DISABLE_LIMIT, true);
        }
        append_popup(menu, limits, locale::get_string(ids::IDS_TRAY_POPUP_2));

        let intervals = win32::CreatePopupMenu();
        append_menu(
            intervals,
            win32::MF_STRING,
            ids::IDM_TRAY_DISABLE_INTERVAL,
            locale::get_string(ids::IDS_TRAY_DISABLE),
        );
        for (i, value) in util::generate_array(config::interval_value(), 1440, 13)
            .iter()
            .enumerate()
            .filter(|(_, v)| **v != 0)
        {
            append_menu(
                intervals,
                win32::MF_STRING,
                ids::IDX_TRAY_POPUP_2 + i as i32,
                format!("{value} {}", if locale::is_ru() { "мин." } else { "min" }),
            );
            if config::interval_value() == *value {
                checked_menu(intervals, ids::IDX_TRAY_POPUP_2 + i as i32, true);
            }
        }
        if !config::get_bool("AutoreductIntervalEnable", false) {
            checked_menu(intervals, ids::IDM_TRAY_DISABLE_INTERVAL, true);
        }
        append_popup(menu, intervals, locale::get_string(ids::IDS_TRAY_POPUP_3));

        append_menu(menu, win32::MF_SEPARATOR, 0, "");
        append_menu(
            menu,
            win32::MF_STRING,
            ids::IDM_TRAY_SETTINGS,
            format!("{}...", locale::get_string(ids::IDS_SETTINGS)),
        );
        append_menu(menu, win32::MF_SEPARATOR, 0, "");
        append_menu(
            menu,
            win32::MF_STRING,
            ids::IDM_TRAY_ABOUT,
            locale::get_string(ids::IDS_ABOUT),
        );
        append_menu(menu, win32::MF_SEPARATOR, 0, "");
        append_menu(
            menu,
            win32::MF_STRING,
            ids::IDM_TRAY_EXIT,
            locale::get_string(ids::IDS_EXIT),
        );
        menu
    }
}

fn build_clean_dropdown() -> HMENU {
    unsafe {
        let menu = win32::CreatePopupMenu();
        append_menu(
            menu,
            win32::MF_STRING,
            ids::IDM_CLEAN_QUICK,
            format!("{}\tCtrl+Enter", locale::messages()[4]),
        );
        append_menu(menu, win32::MF_SEPARATOR, 0, "");
        for (id, bit, _) in [
            (ids::IDM_CLEAN_WORKINGSET, ids::REDUCT_WORKINGSET, 0),
            (
                ids::IDM_CLEAN_SYSTEMFILECACHE,
                ids::REDUCT_SYSTEMFILECACHE,
                0,
            ),
            (
                ids::IDM_CLEAN_MODIFIEDFILECACHE,
                ids::REDUCT_MODIFIEDFILECACHE,
                0,
            ),
            (ids::IDM_CLEAN_MODIFIEDLIST, ids::REDUCT_MODIFIEDLIST, 0),
            (ids::IDM_CLEAN_STANDBYLIST, ids::REDUCT_STANDBYLIST, 0),
            (
                ids::IDM_CLEAN_STANDBYLISTPRIORITY0,
                ids::REDUCT_STANDBYPRIORITY0LIST,
                0,
            ),
            (ids::IDM_CLEAN_REGISTRYCACHE, ids::REDUCT_REGISTRYCACHE, 0),
            (
                ids::IDM_CLEAN_COMBINEMEMORYLISTS,
                ids::REDUCT_COMBINEMEMORYLISTS,
                0,
            ),
        ] {
            append_menu(menu, win32::MF_STRING, id, region_label(bit));
        }
        menu
    }
}

fn show_tray_menu(hwnd: HWND, x: i32, y: i32) {
    unsafe {
        win32::SetForegroundWindow(hwnd);
        let menu = create_tray_menu();
        win32::TrackPopupMenu(menu, win32::TPM_LEFTALIGN, x, y, 0, hwnd, std::ptr::null());
        win32::DestroyMenu(menu);
        win32::PostMessageW(hwnd, win32::WM_NULL, 0, 0);
    }
}

fn show_hide_window(hwnd: HWND) {
    unsafe {
        if win32::IsWindowVisible(hwnd) != win32::FALSE && win32::IsIconic(hwnd) == 0 {
            win32::ShowWindow(hwnd, win32::SW_HIDE);
        } else {
            apply_caption(hwnd);
            win32::ShowWindow(hwnd, win32::SW_SHOWNORMAL);
            win32::SetForegroundWindow(hwnd);
        }
    }
}

fn confirm_dialog(hwnd: HWND, message: &str, key: &str) -> bool {
    if !config::get_bool(key, true) {
        return true;
    }
    CONFIRM.with(|cell| {
        let mut state = cell.borrow_mut();
        state.message = message.to_string();
        state.caption = "Mem Reduct".to_string();
        state.key = key.to_string();
        state.result = false;
        state.dont_ask = false;
    });
    unsafe {
        let class = win32::wide("MemReductConfirm");
        let wnd = win32::WNDCLASSEXW {
            cb_size: std::mem::size_of::<win32::WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(confirm_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: std::ptr::null_mut(),
            h_icon: app_icon(),
            h_cursor: win32::LoadCursorW(std::ptr::null_mut(), win32::IDC_ARROW),
            hbr_background: win32::GetStockObject(win32::COLOR_WINDOW),
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class.as_ptr(),
            h_icon_sm: app_icon(),
        };
        win32::RegisterClassExW(&wnd);
        let title = win32::wide("Mem Reduct");
        let dpi = win32::GetDpiForWindow(hwnd);
        let dialog = win32::CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            win32::WS_POPUPWINDOW | win32::WS_CAPTION | win32::WS_SYSMENU,
            center(style::scale(420, dpi), style::scale(222, dpi)).0,
            center(style::scale(420, dpi), style::scale(222, dpi)).1,
            style::scale(420, dpi),
            style::scale(222, dpi),
            hwnd,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if dialog.is_null() {
            return false;
        }
        win32::EnableWindow(hwnd, win32::FALSE);
        apply_caption(dialog);
        win32::ShowWindow(dialog, win32::SW_SHOWNORMAL);
        win32::SetForegroundWindow(dialog);
        let mut msg = win32::MSG::default();
        while win32::IsWindow(dialog) != 0 {
            let code = win32::GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if code <= 0 {
                if code == 0 {
                    win32::PostQuitMessage(msg.wparam as i32);
                }
                break;
            }
            win32::TranslateMessage(&msg);
            win32::DispatchMessageW(&msg);
        }
        win32::EnableWindow(hwnd, win32::TRUE);
        if win32::IsWindowVisible(hwnd) != 0 {
            win32::SetForegroundWindow(hwnd);
        }
    }
    CONFIRM.with(|cell| cell.borrow().result)
}

fn start_cleanup(hwnd: HWND, source: CleanupSource, mask: u32) {
    if cleanup::is_busy() || unsafe { win32::IsWindowEnabled(hwnd) } == 0 {
        return;
    }
    if mask == 0 && config::mask() == 0 {
        open_settings(hwnd);
        return;
    }
    if source == CleanupSource::Manual
        && !confirm_dialog(
            hwnd,
            &if mask == ids::REDUCT_MASK_QUICK {
                format!(
                    "{}\r\n{}",
                    locale::messages()[4],
                    locale::get_string(ids::IDS_QUESTION)
                )
            } else {
                locale::get_string(ids::IDS_QUESTION)
            },
            "IsShowReductConfirmation",
        )
    {
        return;
    }
    if !is_elevated() {
        if !request_admin(hwnd, &format!("-clean-on-start={mask}")) {
            let text = locale::get_string(ids::IDS_STATUS_NOPRIVILEGES);
            message_box(hwnd, &text, "Mem Reduct", win32::MB_ICONSTOP);
        }
        return;
    }
    cleanup::start(hwnd, source, mask);
}

// ---------------------------------------------------------------------------
// Main window layout and painting
// ---------------------------------------------------------------------------

struct MainLayout {
    header: RECT,
    cards: [RECT; 3],
    progress: RECT,
    button: RECT,
    arrow: RECT,
}

fn main_layout(client: &RECT, dpi: u32) -> MainLayout {
    let s = |v| style::scale(v, dpi);
    let m = s(style::SP_4);
    let header = RECT {
        left: m,
        top: m,
        right: client.right - m,
        bottom: m + s(40),
    };
    let button_h = s(42);
    let button = RECT {
        left: m,
        top: client.bottom - button_h - m,
        right: client.right - m,
        bottom: client.bottom - m,
    };
    let arrow = RECT {
        left: button.right - s(34),
        top: button.top,
        right: button.right,
        bottom: button.bottom,
    };
    let progress = RECT {
        left: m,
        top: button.top - s(46),
        right: client.right - m,
        bottom: button.top - s(6),
    };
    let area_top = header.bottom + s(style::SP_2);
    let area_bottom = progress.top - s(style::SP_2);
    let gap = s(style::SP_2);
    let card_h = ((area_bottom - area_top - 2 * gap) / 3).max(s(60));
    let cards = [
        RECT {
            left: m,
            top: area_top,
            right: client.right - m,
            bottom: area_top + card_h,
        },
        RECT {
            left: m,
            top: area_top + card_h + gap,
            right: client.right - m,
            bottom: area_top + 2 * card_h + gap,
        },
        RECT {
            left: m,
            top: area_top + 2 * (card_h + gap),
            right: client.right - m,
            bottom: area_top + 3 * card_h + 2 * gap,
        },
    ];
    MainLayout {
        header,
        cards,
        progress,
        button,
        arrow,
    }
}

fn settings_button(l: &MainLayout, dpi: u32) -> RECT {
    let r = l.progress;
    RECT {
        left: r.right - style::scale(116, dpi),
        top: r.top + style::scale(4, dpi),
        bottom: r.bottom - style::scale(4, dpi),
        ..r
    }
}
fn main_hit(l: &MainLayout, dpi: u32, x: i32, y: i32) -> Option<Zone> {
    if style::hit(&menu_button(l, dpi), x, y) {
        Some(Zone::Menu)
    } else if style::hit(&settings_button(l, dpi), x, y) {
        Some(Zone::Settings)
    } else if style::hit(&l.arrow, x, y) {
        Some(Zone::CleanArrow)
    } else if style::hit(&l.button, x, y) {
        Some(Zone::Clean)
    } else {
        None
    }
}
fn menu_button(l: &MainLayout, dpi: u32) -> RECT {
    RECT {
        right: l.header.left + style::scale(38, dpi),
        ..l.header
    }
}
fn show_main_menu(hwnd: HWND, dpi: u32) {
    unsafe {
        let r = menu_button(&main_layout(&style::client_rect(hwnd), dpi), dpi);
        let mut pt = win32::POINT {
            x: r.left,
            y: r.bottom,
        };
        win32::ClientToScreen(hwnd, &mut pt);
        let menu = create_main_menu();
        let id = win32::TrackPopupMenu(
            menu,
            win32::TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        win32::DestroyMenu(menu);
        if id != 0 {
            handle_main_command(hwnd, id);
        }
    }
}
fn paint_main(hwnd: HWND, hdc: HDC, state: &mut AppState) {
    let p = state.palette();
    let client = style::client_rect(hwnd);
    let l = main_layout(&client, state.dpi);
    let s = |v| style::scale(v, state.dpi);
    let busy = cleanup::is_busy();

    style::fill(hdc, &client, p.bg);

    // Header: title + status pill
    let menu = menu_button(&l, state.dpi);
    let bg = if state.pressed == Some(Zone::Menu) {
        p.border
    } else if state.hover == Some(Zone::Menu) {
        p.surface_hover
    } else {
        p.surface_high
    };
    style::rounded(hdc, &menu, bg, bg, s(10));
    for dy in [14, 20, 26] {
        let y = menu.top + s(dy);
        style::fill(
            hdc,
            &RECT {
                left: menu.left + s(11),
                right: menu.right - s(11),
                top: y,
                bottom: y + s(2),
            },
            p.text,
        );
    }
    let mut title_rect = RECT {
        left: menu.right + s(12),
        top: l.header.top,
        right: l.header.right - s(110),
        bottom: l.header.bottom,
    };
    style::text(
        hdc,
        "Mem Reduct",
        &mut title_rect,
        state.fonts[2],
        p.text,
        win32::DT_LEFT | win32::DT_VCENTER | win32::DT_SINGLELINE | win32::DT_NOPREFIX,
    );
    let ru = locale::is_ru();
    let status = locale::extras()[usize::from(busy)];
    let pill = RECT {
        left: l.header.right - s(104),
        top: l.header.top + s(6),
        right: l.header.right,
        bottom: l.header.bottom - s(6),
    };
    style::rounded(hdc, &pill, p.surface_high, p.border, s(8));
    let dot = RECT {
        left: pill.left + s(8),
        top: (pill.top + pill.bottom) / 2 - s(3),
        right: pill.left + s(14),
        bottom: (pill.top + pill.bottom) / 2 + s(3),
    };
    let dot_color = if busy { p.warning } else { p.accent };
    style::rounded(hdc, &dot, dot_color, dot_color, s(3));
    let mut status_rect = RECT {
        left: dot.right + s(6),
        top: pill.top,
        right: pill.right - s(4),
        bottom: pill.bottom,
    };
    style::text(
        hdc,
        status,
        &mut status_rect,
        state.fonts[0],
        p.text_muted,
        win32::DT_LEFT | win32::DT_VCENTER | win32::DT_SINGLELINE | win32::DT_NOPREFIX,
    );

    // Three group cards
    let groups = [
        locale::get_string(ids::IDS_GROUP_1),
        locale::get_string(ids::IDS_GROUP_2),
        locale::get_string(ids::IDS_GROUP_3),
    ];
    let usage = [
        state.info.physical_memory,
        state.info.page_file,
        state.info.system_cache,
    ];
    let flags = win32::DT_SINGLELINE | win32::DT_VCENTER | win32::DT_NOPREFIX;
    let config::MonitorOptions { warn, danger, .. } = config::monitor();
    for (g, card) in l.cards.iter().enumerate() {
        let u = &usage[g];
        let tint = if u.percent >= danger {
            p.danger
        } else if u.percent >= warn {
            p.warning
        } else {
            p.accent
        };
        style::rounded(hdc, card, p.surface, p.border, s(12));
        let inner = style::inset(*card, s(16), s(7), s(16), s(7));
        let mut head = RECT {
            bottom: inner.top + s(27),
            ..inner
        };
        style::text(hdc, &groups[g], &mut head, state.fonts[1], p.text, flags);
        let valid = u.total_bytes > 0;
        let pct = if valid {
            format!("{:.1}%", u.percent_f)
        } else {
            "—".into()
        };
        style::text(
            hdc,
            &pct,
            &mut head,
            state.fonts[2],
            tint,
            flags | win32::DT_RIGHT,
        );
        let y = (inner.top + inner.bottom) / 2 - s(3);
        let bar = RECT {
            top: y,
            bottom: y + s(7),
            ..inner
        };
        style::rounded(hdc, &bar, p.surface_hover, p.surface_hover, s(4));
        let w = ((bar.right - bar.left) as f64 * (u.percent_f / 100.).clamp(0., 1.)) as i32;
        if w > 0 {
            let fill = RECT {
                right: bar.left + w,
                ..bar
            };
            style::rounded(hdc, &fill, tint, tint, s(4));
        }
        let mut detail = RECT {
            top: bar.bottom + s(3),
            ..inner
        };
        if valid {
            let used = format!(
                "{} / {}",
                util::format_bytesize64(u.used_bytes),
                util::format_bytesize64(u.total_bytes)
            );
            let free = format!(
                "{} {}",
                locale::get_string(ids::IDS_ITEM_2),
                util::format_bytesize64(u.free_bytes)
            );
            style::text(hdc, &used, &mut detail, state.fonts[0], p.text_muted, flags);
            style::text(
                hdc,
                &free,
                &mut detail,
                state.fonts[1],
                p.accent,
                flags | win32::DT_RIGHT,
            );
        }
    }

    // Progress / last result area
    let bar = RECT {
        left: l.progress.left,
        top: l.progress.top + s(20),
        right: l.progress.right,
        bottom: l.progress.top + s(28),
    };
    if let Some(prog) = &state.progress {
        style::rounded(hdc, &bar, p.surface_high, p.border, s(4));
        let pct = (prog.done as f64 / prog.total.max(1) as f64).min(1.0);
        if pct > 0.0 {
            let fill_rect = RECT {
                left: bar.left + 1,
                top: bar.top + 1,
                right: bar.left + 1 + ((bar.right - bar.left - 2) as f64 * pct) as i32,
                bottom: bar.bottom - 1,
            };
            style::rounded(hdc, &fill_rect, p.accent, p.accent, s(3));
        }
        let label = region_label(prog.mask);
        let mut label_rect = RECT {
            left: l.progress.left,
            top: l.progress.top,
            right: l.progress.right - s(60),
            bottom: bar.top,
        };
        style::text(
            hdc,
            &format!("{}: {}", locale::get_string(ids::IDS_CLEAN), label),
            &mut label_rect,
            state.fonts[0],
            p.text_muted,
            win32::DT_LEFT | flags,
        );
        let mut pct_rect = RECT {
            left: l.progress.right - s(60),
            top: l.progress.top,
            right: l.progress.right,
            bottom: bar.top,
        };
        style::text(
            hdc,
            &format!("{} / {}", prog.done, prog.total),
            &mut pct_rect,
            state.fonts[0],
            p.accent,
            win32::DT_RIGHT | flags,
        );
    } else {
        let last = if let Some((ok, failed, skipped)) = state.summary {
            let bytes = util::format_bytesize64(state.last_observed);
            let ms = state.last_duration;
            match (ru, ok, failed + skipped) {
                (true, 0, _) => "Очистка не выполнена".into(),
                (false, 0, _) => locale::messages()[1].into(),
                (true, _, 0) => format!("Освобождено {bytes} за {ms} мс"),
                (false, _, 0) => format!("+{bytes}  ·  {ms} ms"),
                (true, _, _) => format!("{bytes}  ·  Ошибок: {failed}  ·  Пропущено: {skipped}"),
                _ => format!("{bytes}  ·  × {failed}  ·  – {skipped}"),
            }
        } else {
            format!("Enter   {}", locale::get_string(ids::IDS_CLEAN))
        };
        let mut label_rect = l.progress;
        let mut settings = settings_button(&l, state.dpi);
        label_rect.right = settings.left - s(4);
        style::rounded(
            hdc,
            &settings,
            if state.pressed == Some(Zone::Settings) {
                p.border
            } else if state.hover == Some(Zone::Settings) {
                p.surface_hover
            } else {
                p.surface_high
            },
            p.border,
            s(8),
        );
        style::text(
            hdc,
            &format!("{}  F2", locale::get_string(ids::IDS_SETTINGS)),
            &mut settings,
            state.fonts[1],
            p.text,
            flags | win32::DT_CENTER,
        );
        style::text(
            hdc,
            &last,
            &mut label_rect,
            state.fonts[0],
            p.text_muted,
            win32::DT_LEFT | flags,
        );
    }

    // Primary split button
    let hovered = state.hover == Some(Zone::Clean);
    let pressed = state.pressed == Some(Zone::Clean) || state.pressed == Some(Zone::CleanArrow);
    let btn_color = if busy {
        p.surface_high
    } else if pressed {
        p.accent_pressed
    } else if hovered {
        p.accent_hover
    } else {
        p.accent
    };
    let btn_text = if busy { p.text_muted } else { p.accent_text };
    style::rounded(
        hdc,
        &l.button,
        btn_color,
        if busy { p.border } else { btn_color },
        s(8),
    );
    if !busy && state.hover == Some(Zone::CleanArrow) {
        style::rounded(
            hdc,
            &style::inset(l.arrow, s(2), s(3), s(3), s(3)),
            p.accent_hover,
            p.accent_hover,
            s(6),
        );
    }
    style::line(
        hdc,
        l.arrow.left,
        l.button.top + s(4),
        l.arrow.left,
        l.button.bottom - s(4),
        if busy { p.border } else { p.accent_pressed },
    );
    let mut btn_label = RECT {
        left: l.button.left,
        top: l.button.top,
        right: l.arrow.left,
        bottom: l.button.bottom,
    };
    style::text(
        hdc,
        &locale::get_string(ids::IDS_CLEAN),
        &mut btn_label,
        state.fonts[1],
        btn_text,
        win32::DT_CENTER | flags,
    );
    let cx = (l.arrow.left + l.arrow.right) / 2;
    let cy = (l.button.top + l.button.bottom) / 2;
    let d = s(4);
    style::line(hdc, cx - d, cy - d / 2, cx, cy + d / 2, btn_text);
    style::line(hdc, cx, cy + d / 2, cx + d, cy - d / 2, btn_text);
}

#[cfg(embedded_icon)]
fn app_icon() -> win32::HICON {
    unsafe {
        win32::LoadIconW(
            win32::GetModuleHandleW(std::ptr::null()),
            std::ptr::without_provenance(1),
        )
    }
}
#[cfg(not(embedded_icon))]
fn app_icon() -> win32::HICON {
    static ICON: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *ICON.get_or_init(|| {
        let ico = include_bytes!("res/memreduct.ico");
        let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
        let entry = ico[6..]
            .as_chunks::<16>()
            .0
            .iter()
            .take(count)
            .min_by_key(|r| r[0].abs_diff(32))
            .expect("icon directory");
        let n = u32::from_le_bytes(entry[8..12].try_into().unwrap());
        let start = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        let mut data = ico[start..start + n as usize].to_vec();
        unsafe {
            win32::CreateIconFromResourceEx(data.as_mut_ptr(), n, 1, 0x30000, 32, 32, 0) as usize
        }
    }) as win32::HICON
}
fn apply_caption(hwnd: HWND) {
    let p = style::palette();
    let dark = u32::from(crate::config::get_bool("UseDarkTheme", true));
    type SetAttr = unsafe extern "system" fn(HWND, u32, *const u32, u32) -> i32;
    static SET: std::sync::OnceLock<Option<SetAttr>> = std::sync::OnceLock::new();
    unsafe {
        let Some(set) = SET.get_or_init(|| {
            let lib = win32::LoadLibraryExW(
                win32::wide("dwmapi.dll").as_ptr(),
                std::ptr::null_mut(),
                0x800,
            );
            if lib.is_null() {
                return None;
            }
            let f = win32::GetProcAddress(lib, c"DwmSetWindowAttribute".as_ptr().cast());
            if f.is_null() {
                return None;
            }
            Some(std::mem::transmute::<*mut std::ffi::c_void, SetAttr>(f))
        }) else {
            return;
        };
        for (attr, val) in [(20, dark), (35, p.bg), (36, p.text), (34, p.border)] {
            set(hwnd, attr, &val, 4);
        }
    }
}
fn update_theme() {
    style::reset_palette();
    let windows = STATE.with(|c| c.borrow().as_ref().map(|s| [s.hwnd, s.settings_hwnd]));
    if let Some(windows) = windows {
        for hwnd in windows {
            if !hwnd.is_null() {
                apply_caption(hwnd);
                unsafe {
                    win32::InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
        }
    }
}
fn invalidate_main() {
    STATE.with(|cell| {
        if let Some(state) = cell.borrow().as_ref() {
            if !state.hwnd.is_null() {
                unsafe {
                    win32::InvalidateRect(state.hwnd, std::ptr::null(), win32::TRUE);
                }
            }
        }
    });
}

fn timer_callback(hwnd: HWND) {
    let info = meminfo::get_memory_info();
    let mut start_clean = false;
    if unsafe { win32::IsWindowEnabled(hwnd) } != 0 && is_elevated() && !cleanup::is_busy() {
        let elapsed = cleanup::elapsed_seconds();
        let options = config::monitor();
        start_clean = (elapsed >= ids::AUTOREDUCT_COOLDOWN
            && options
                .limit
                .is_some_and(|limit| info.physical_memory.percent >= limit))
            || options.interval.is_some_and(|seconds| elapsed >= seconds);
    }

    STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        if let Some(state) = state.as_mut() {
            let percent = info.physical_memory.percent;
            let changed = state.tray.hicon.is_null() || state.tray.ms_prev != percent;
            state.info = info;
            if changed {
                state.tray.ms_prev = percent;
                tray::create_icon(&mut state.tray, percent);
            }
            let i = &state.info;
            let tooltip = format!(
                "{}: {:.1}%\r\n{}: {:.1}%\r\n{}: {:.1}%",
                locale::get_string(ids::IDS_GROUP_1),
                i.physical_memory.percent_f,
                locale::get_string(ids::IDS_GROUP_2),
                i.page_file.percent_f,
                locale::get_string(ids::IDS_GROUP_3),
                i.system_cache.percent_f,
            );
            let now = unsafe { win32::GetTickCount64() };
            if changed || state.last_tip != tooltip || now.saturating_sub(state.tip_tick) >= 15000 {
                tray::set_icon(hwnd, &mut state.tray, &tooltip);
                state.last_tip = tooltip;
                state.tip_tick = now;
            }
        }
    });
    unsafe {
        if win32::IsWindowVisible(hwnd) != 0 && win32::IsIconic(hwnd) == 0 {
            win32::InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }
    if start_clean {
        cleanup::start(hwnd, CleanupSource::Auto, 0);
    }
}

// ---------------------------------------------------------------------------
// Settings window (custom-drawn, no common controls)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Kind {
    Check,
    Button,
    Edit,
    Combo,
    Color,
}

#[derive(Clone)]
struct Ctrl {
    id: i32,
    rect: RECT,
    zone: Zone,
    kind: Kind,
    label: String,
    value: String,
    color: u32,
    checked: bool,
}

fn c(
    id: i32,
    rect: RECT,
    zone: Zone,
    kind: Kind,
    label: impl Into<String>,
    value: impl Into<String>,
    color: u32,
    checked: bool,
) -> Ctrl {
    Ctrl {
        id,
        rect,
        zone,
        kind,
        label: label.into(),
        value: value.into(),
        color,
        checked,
    }
}

fn settings_layout(client: &RECT, dpi: u32) -> (RECT, [RECT; 5], RECT, RECT, RECT) {
    let s = |v| style::scale(v, dpi);
    let m = s(style::SP_3);
    let tabs = [0, 1, 2, 3, 4].map(|i| RECT {
        left: m,
        top: m + s(52 + i * 44),
        right: m + s(144),
        bottom: m + s(92 + i * 44),
    });
    let content = RECT {
        left: m + s(156),
        top: m,
        right: client.right - m,
        bottom: client.bottom - m - s(52),
    };
    let footer = RECT {
        left: m,
        top: client.bottom - m - s(36),
        right: client.right - m,
        bottom: client.bottom - m,
    };
    let reset = RECT {
        left: footer.left,
        top: footer.top,
        right: footer.left + s(100),
        bottom: footer.bottom,
    };
    let close = RECT {
        left: footer.right - s(100),
        top: footer.top,
        right: footer.right,
        bottom: footer.bottom,
    };
    (content, tabs, footer, reset, close)
}

fn build_controls(page: usize, content: &RECT, dpi: u32) -> Vec<Ctrl> {
    let s = |v| style::scale(v, dpi);
    let mut out = Vec::new();
    let x = content.left + s(style::SP_2);
    let w = content.right - content.left - s(2 * style::SP_2);
    let mut y = content.top + s(style::SP_2);
    let row = s(36);
    let check = |id, label, y, checked| {
        c(
            id,
            RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + row,
            },
            Zone::Control(id),
            Kind::Check,
            label,
            "",
            0,
            checked,
        )
    };

    match page {
        0 => {
            let entries = [
                (
                    ids::IDC_ALWAYSONTOP_CHK,
                    ids::IDS_ALWAYSONTOP_CHK,
                    config::get_bool("AlwaysOnTop", false),
                ),
                (
                    ids::IDC_LOADONSTARTUP_CHK,
                    ids::IDS_LOADONSTARTUP_CHK,
                    crate::system::autorun_enabled(),
                ),
                (
                    ids::IDC_STARTMINIMIZED_CHK,
                    ids::IDS_STARTMINIMIZED_CHK,
                    config::get_bool("IsStartMinimized", false),
                ),
                (
                    ids::IDC_REDUCTCONFIRMATION_CHK,
                    ids::IDS_REDUCTCONFIRMATION_CHK,
                    config::get_bool("IsShowReductConfirmation", true),
                ),
                (
                    ids::IDC_SKIPUACWARNING_CHK,
                    ids::IDS_SKIPUACWARNING_CHK,
                    config::get_bool("ElevateOnStart", false),
                ),
                (
                    ids::IDC_AUTO_UPDATE,
                    ids::IDS_CHECKUPDATES_CHK,
                    config::get_bool("CheckUpdates", false),
                ),
            ];
            for (id, sid, val) in entries {
                out.push(check(id, locale::get_string(sid), y, val));
                y += row;
            }
            y += s(style::SP_4);
            let cur = locale::current_language();
            let lang = if cur.eq_ignore_ascii_case("Russian") {
                "Русский".to_string()
            } else if cur.is_empty() {
                "English".into()
            } else {
                cur
            };
            out.push(c(
                ids::IDC_LANGUAGE,
                RECT {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + s(34),
                },
                Zone::Language,
                Kind::Button,
                locale::get_string(ids::IDS_LANGUAGE),
                lang,
                0,
                false,
            ));
            y += s(48);
            out.push(c(
                ids::IDM_CHECKUPDATES,
                RECT {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + s(36),
                },
                Zone::Control(ids::IDM_CHECKUPDATES),
                Kind::Button,
                locale::get_string(ids::IDS_CHECKUPDATES),
                env!("CARGO_PKG_VERSION"),
                0,
                false,
            ));
        }
        1 => {
            let mask = config::mask();
            for (i, (_, bit, _sid)) in region_menu_items().iter().enumerate() {
                let label = region_label(*bit);
                out.push(check(
                    ids::IDC_REGION_BASE + i as i32,
                    label,
                    y,
                    (mask & bit) == *bit,
                ));
                y += row;
            }
            y += s(style::SP_3);
            let entries = [
                (
                    ids::IDC_AUTOREDUCTENABLE_CHK,
                    ids::IDS_AUTOREDUCTENABLE_CHK,
                    config::get_bool("AutoreductEnable", false),
                    config::limit_value(),
                ),
                (
                    ids::IDC_AUTOREDUCTINTERVALENABLE_CHK,
                    ids::IDS_AUTOREDUCTINTERVALENABLE_CHK,
                    config::get_bool("AutoreductIntervalEnable", false),
                    config::interval_value(),
                ),
            ];
            for (id, sid, on, value) in entries {
                out.push(c(
                    id,
                    RECT {
                        left: x,
                        top: y,
                        right: x + w - s(120),
                        bottom: y + row,
                    },
                    Zone::Control(id),
                    Kind::Check,
                    locale::get_string(sid),
                    "",
                    0,
                    on,
                ));
                let num = RECT {
                    left: x + w - s(116),
                    top: y + s(4),
                    right: x + w - s(54),
                    bottom: y + row - s(4),
                };
                out.push(c(
                    id + 1,
                    num,
                    Zone::Control(id + 1),
                    Kind::Edit,
                    "",
                    value.to_string(),
                    0,
                    false,
                ));
                out.push(c(
                    id + 2,
                    RECT {
                        left: num.right + s(2),
                        top: num.top,
                        right: num.right + s(24),
                        bottom: num.bottom,
                    },
                    Zone::Number(id + 1, 1),
                    Kind::Button,
                    "+",
                    "",
                    0,
                    false,
                ));
                out.push(c(
                    id + 3,
                    RECT {
                        left: num.right + s(26),
                        top: num.top,
                        right: num.right + s(50),
                        bottom: num.bottom,
                    },
                    Zone::Number(id + 1, -1),
                    Kind::Button,
                    "-",
                    "",
                    0,
                    false,
                ));
                y += row;
            }
            y += s(style::SP_3);
            let hotkey = config::get_long(
                "HotkeyClean",
                util::make_word(win32::VK_F1 as u8, win32::HOTKEYF_CONTROL) as i64,
            ) as u16;
            out.push(c(
                ids::IDC_HOTKEY_CLEAN_CHK,
                RECT {
                    left: x,
                    top: y,
                    right: x + w - s(120),
                    bottom: y + row,
                },
                Zone::Control(ids::IDC_HOTKEY_CLEAN_CHK),
                Kind::Check,
                locale::get_string(ids::IDS_HOTKEY_CLEAN_CHK),
                "",
                0,
                config::get_bool("HotkeyCleanEnable", false),
            ));
            let label = if hotkey == 0 {
                "—".to_string()
            } else {
                let mut parts = Vec::<String>::new();
                if (util::hi_byte(hotkey) & win32::HOTKEYF_CONTROL) != 0 {
                    parts.push("Ctrl".into());
                }
                if (util::hi_byte(hotkey) & win32::HOTKEYF_ALT) != 0 {
                    parts.push("Alt".into());
                }
                if (util::hi_byte(hotkey) & win32::HOTKEYF_SHIFT) != 0 {
                    parts.push("Shift".into());
                }
                let k = util::lo_byte(hotkey);
                parts.push(match k {
                    112..=135 => format!("F{}", k - 111),
                    48..=57 | 65..=90 => (k as char).to_string(),
                    _ => format!("VK {k}"),
                });
                parts.join("+")
            };
            out.push(c(
                ids::IDC_HOTKEY_CLEAN,
                RECT {
                    left: x + w - s(116),
                    top: y + s(4),
                    right: x + w,
                    bottom: y + row - s(4),
                },
                Zone::Control(ids::IDC_HOTKEY_CLEAN),
                Kind::Button,
                label,
                "",
                0,
                false,
            ));
        }
        2 => {
            let entries = [
                (
                    ids::IDC_TRAYUSETRANSPARENCY_CHK,
                    ids::IDS_TRAYUSETRANSPARENCY_CHK,
                    config::get_bool("TrayUseTransparency", false),
                ),
                (
                    ids::IDC_TRAYSHOWBORDER_CHK,
                    ids::IDS_TRAYSHOWBORDER_CHK,
                    config::get_bool("TrayShowBorder", false),
                ),
                (
                    ids::IDC_TRAYROUNDCORNERS_CHK,
                    ids::IDS_TRAYROUNDCORNERS_CHK,
                    config::get_bool("TrayRoundCorners", false),
                ),
                (
                    ids::IDC_TRAYCHANGEBG_CHK,
                    ids::IDS_TRAYCHANGEBG_CHK,
                    config::get_bool("TrayChangeBg", true),
                ),
                (
                    ids::IDC_TRAYUSEANTIALIASING_CHK,
                    ids::IDS_TRAYUSEANTIALIASING_CHK,
                    config::get_bool("TrayUseAntialiasing", false),
                ),
            ];
            for (id, sid, on) in entries {
                out.push(check(id, locale::get_string(sid), y, on));
                y += row;
            }
            y += s(style::SP_3);
            out.push(c(
                ids::IDC_FONT,
                RECT {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + s(34),
                },
                Zone::Font,
                Kind::Button,
                locale::get_string(ids::IDS_FONT_HINT),
                config::get_string("TrayFont", "Lucida Console;8;400"),
                0,
                false,
            ));
            y += s(42);
            let colors = [
                (
                    ids::IDS_COLOR_TEXT_HINT,
                    "TrayColorText",
                    ids::TRAY_COLOR_TEXT,
                ),
                (
                    ids::IDS_COLOR_BACKGROUND_HINT,
                    "TrayColorBg",
                    ids::TRAY_COLOR_BG,
                ),
                (
                    ids::IDS_COLOR_WARNING_HINT,
                    "TrayColorWarning",
                    ids::TRAY_COLOR_WARNING,
                ),
                (
                    ids::IDS_COLOR_DANGER_HINT,
                    "TrayColorDanger",
                    ids::TRAY_COLOR_DANGER,
                ),
            ];
            for (i, (sid, key, default)) in colors.iter().enumerate() {
                out.push(c(
                    ids::IDC_COLOR_BASE + i as i32,
                    RECT {
                        left: x + w - s(80),
                        top: y,
                        right: x + w,
                        bottom: y + s(26),
                    },
                    Zone::Color(i),
                    Kind::Color,
                    locale::get_string(*sid),
                    format!(
                        "#{:06X}",
                        config::get_ulong(key, *default).swap_bytes() >> 8
                    ),
                    config::get_ulong(key, *default),
                    false,
                ));
                y += s(32);
            }
            // Draw labels separately in paint for color rows using fixed y positions.
        }
        3 => {
            let entries = [
                (
                    ids::IDS_TRAYLEVELWARNING_HINT,
                    ids::IDC_TRAYLEVELWARNING,
                    config::warning_value(),
                ),
                (
                    ids::IDS_TRAYLEVELDANGER_HINT,
                    ids::IDC_TRAYLEVELDANGER,
                    config::danger_value(),
                ),
            ];
            for (sid, id, value) in entries {
                out.push(c(
                    id,
                    RECT {
                        left: x,
                        top: y,
                        right: x + w - s(80),
                        bottom: y + row,
                    },
                    Zone::Control(id),
                    Kind::Edit,
                    locale::get_string(sid),
                    value.to_string(),
                    0,
                    false,
                ));
                let num = RECT {
                    left: x + w - s(76),
                    top: y + s(4),
                    right: x + w - s(34),
                    bottom: y + row - s(4),
                };
                out.push(c(
                    id + 1,
                    num,
                    Zone::Number(id, 1),
                    Kind::Button,
                    "+",
                    "",
                    0,
                    false,
                ));
                out.push(c(
                    id + 2,
                    RECT {
                        left: num.right + s(2),
                        top: num.top,
                        right: num.right + s(26),
                        bottom: num.bottom,
                    },
                    Zone::Number(id, -1),
                    Kind::Button,
                    "-",
                    "",
                    0,
                    false,
                ));
                y += row + s(4);
            }
            y += s(style::SP_3);
            let actions = [
                locale::get_string(ids::IDS_TRAY_ACTION_1),
                locale::get_string(ids::IDS_TRAY_ACTION_2),
                locale::get_string(ids::IDS_TRAY_ACTION_3),
            ];
            for (id, sid, key, default) in [
                (
                    ids::IDC_TRAYACTIONSC,
                    ids::IDS_TRAYACTIONSC_HINT,
                    "TrayActionDc",
                    0,
                ),
                (
                    ids::IDC_TRAYACTIONMC,
                    ids::IDS_TRAYACTIONMC_HINT,
                    "TrayActionMc",
                    1,
                ),
            ] {
                out.push(c(
                    id,
                    RECT {
                        left: x,
                        top: y,
                        right: x + w,
                        bottom: y + s(34),
                    },
                    Zone::Combo(id, 1),
                    Kind::Combo,
                    locale::get_string(sid),
                    actions[config::get_long(key, default).clamp(0, 2) as usize].clone(),
                    0,
                    false,
                ));
                y += s(40);
            }
            out.push(check(
                ids::IDC_SHOW_CLEAN_RESULT_CHK,
                locale::get_string(ids::IDS_SHOW_CLEAN_RESULT_CHK),
                y,
                config::get_bool("BalloonCleanResults", true),
            ));
            y += row;
            out.push(check(
                ids::IDC_NOTIFICATIONSOUND_CHK,
                locale::get_string(ids::IDS_NOTIFICATIONSOUND_CHK),
                y,
                config::get_bool("IsNotificationsSound", true),
            ));
        }
        _ => {
            let entries = [
                (
                    ids::IDC_ALLOWSTANDBYLISTCLEANUP_CHK,
                    ids::IDS_ALLOWSTANDBYLISTCLEANUP_CHK,
                    config::get_bool("IsAllowStandbyListCleanup", false),
                ),
                (
                    ids::IDC_LOGRESULTS_CHK,
                    ids::IDS_LOGRESULTS_CHK,
                    config::get_bool("LogCleanResults", false),
                ),
                (
                    ids::IDC_USEDARKTHEME_CHK,
                    ids::IDS_USEDARKTHEME,
                    config::get_bool("UseDarkTheme", true),
                ),
            ];
            for (id, sid, on) in entries {
                out.push(check(id, locale::get_string(sid), y, on));
                y += row + s(4);
            }
            y += s(24);
            let current = config::get_ulong("ThemeAccent", DARK.accent);
            for (i, color) in style::ACCENTS.into_iter().enumerate() {
                let left = x + i as i32 * w / 6;
                out.push(c(
                    500 + i as i32,
                    RECT {
                        left,
                        top: y,
                        right: left + w / 6 - s(6),
                        bottom: y + s(38),
                    },
                    Zone::Accent(i),
                    Kind::Color,
                    "",
                    "",
                    color,
                    current == color,
                ));
            }
            y += s(54);
            out.push(c(
                506,
                RECT {
                    left: x + w - s(100),
                    top: y,
                    right: x + w,
                    bottom: y + s(34),
                },
                Zone::Color(4),
                Kind::Color,
                locale::extras()[3],
                format!("#{:06X}", current.swap_bytes() >> 8),
                current,
                false,
            ));
        }
    }
    out
}

fn paint_settings(hwnd: HWND, hdc: HDC, state: &mut AppState) {
    let p = state.palette();
    let client = style::client_rect(hwnd);
    let (content, tabs, _footer, reset, close) = settings_layout(&client, state.dpi);
    let s = |v| style::scale(v, state.dpi);
    let flags = win32::DT_SINGLELINE | win32::DT_VCENTER | win32::DT_NOPREFIX;

    style::fill(hdc, &client, p.bg);
    let ru = locale::is_ru();
    let mut titles = if ru {
        [
            "Общие",
            "Память",
            "Значок трея",
            "Действия",
            "Дополнительно",
        ]
    } else {
        ["General", "Memory", "Tray icon", "Actions", "Advanced"]
    };
    let translated = [
        ids::IDS_SETTINGS_GENERAL,
        ids::IDS_SETTINGS_MEMORY,
        ids::IDS_SETTINGS_APPEARANCE,
        ids::IDS_SETTINGS_TRAY,
        ids::IDS_TITLE_ADVANCED,
    ]
    .map(locale::get_string);
    if !ru {
        titles = translated.each_ref().map(String::as_str);
    }
    let mut title = RECT {
        top: content.top,
        bottom: content.top + s(40),
        ..tabs[0]
    };
    style::text(
        hdc,
        &locale::get_string(ids::IDS_SETTINGS),
        &mut title,
        state.fonts[2],
        p.text,
        flags | win32::DT_CENTER,
    );
    for (i, tab) in tabs.iter().enumerate() {
        let active = i == state.page;
        let hover = state.hover == Some(Zone::Tab(i));
        let fill = if active {
            p.surface_high
        } else if hover {
            p.surface_hover
        } else {
            p.bg
        };
        style::rounded(hdc, tab, fill, fill, s(6));
        let mut r = *tab;
        style::text(
            hdc,
            titles[i],
            &mut r,
            state.fonts[if active { 1 } else { 0 }],
            if active { p.accent } else { p.text_muted },
            win32::DT_CENTER | flags,
        );
    }

    style::rounded(hdc, &content, p.surface, p.border, s(8));
    if state.controls.is_empty() {
        state.controls = build_controls(state.page, &content, state.dpi);
    }
    let controls = &state.controls;
    for ctrl in controls {
        let hover = state.hover == Some(ctrl.zone);
        let pressed = state.pressed == Some(ctrl.zone);
        match ctrl.kind {
            Kind::Check => {
                if hover {
                    style::rounded(hdc, &ctrl.rect, p.surface_hover, p.surface_hover, s(6));
                }
                let box_size = s(18);
                let box_r = RECT {
                    left: ctrl.rect.left + s(4),
                    top: ctrl.rect.top + (ctrl.rect.bottom - ctrl.rect.top - box_size) / 2,
                    right: ctrl.rect.left + s(4) + box_size,
                    bottom: ctrl.rect.top + (ctrl.rect.bottom - ctrl.rect.top + box_size) / 2,
                };
                let bg = if ctrl.checked {
                    p.accent
                } else if hover {
                    p.surface_hover
                } else {
                    p.surface_high
                };
                style::rounded(
                    hdc,
                    &box_r,
                    bg,
                    if ctrl.checked { p.accent } else { p.border },
                    s(4),
                );
                if ctrl.checked {
                    style::line(
                        hdc,
                        box_r.left + s(4),
                        box_r.top + box_size / 2,
                        box_r.left + s(7),
                        box_r.bottom - s(5),
                        p.accent_text,
                    );
                    style::line(
                        hdc,
                        box_r.left + s(7),
                        box_r.bottom - s(5),
                        box_r.right - s(4),
                        box_r.top + s(5),
                        p.accent_text,
                    );
                }
                let mut label_r = RECT {
                    left: box_r.right + s(10),
                    top: ctrl.rect.top,
                    right: ctrl.rect.right - s(4),
                    bottom: ctrl.rect.bottom,
                };
                style::text(
                    hdc,
                    &ctrl.label,
                    &mut label_r,
                    state.fonts[0],
                    p.text,
                    win32::DT_LEFT | flags,
                );
            }
            Kind::Color => {
                if matches!(ctrl.zone, Zone::Accent(_)) {
                    let r = ctrl.rect;
                    if ctrl.checked || hover {
                        style::rounded(
                            hdc,
                            &r,
                            p.surface,
                            if ctrl.checked { p.text } else { p.text_muted },
                            s(11),
                        );
                    }
                    let pad = if pressed {
                        s(7)
                    } else if hover {
                        s(2)
                    } else {
                        s(4)
                    };
                    style::rounded(
                        hdc,
                        &style::inset(r, pad, pad, pad, pad),
                        ctrl.color,
                        ctrl.color,
                        s(8),
                    );
                    continue;
                }
                let mut label_r = RECT {
                    left: content.left + s(style::SP_2),
                    top: ctrl.rect.top,
                    right: ctrl.rect.left - s(8),
                    bottom: ctrl.rect.bottom,
                };
                style::text(
                    hdc,
                    &ctrl.label,
                    &mut label_r,
                    state.fonts[0],
                    p.text,
                    win32::DT_LEFT | flags,
                );
                style::rounded(
                    hdc,
                    &ctrl.rect,
                    ctrl.color,
                    if hover { p.text } else { p.border },
                    s(6),
                );
                let mut val_r = style::inset(ctrl.rect, s(4), 0, s(4), 0);
                style::text(
                    hdc,
                    &ctrl.value,
                    &mut val_r,
                    state.fonts[0],
                    if (ctrl.color & 255) * 299
                        + ((ctrl.color >> 8) & 255) * 587
                        + ((ctrl.color >> 16) & 255) * 114
                        > 135000
                    {
                        0
                    } else {
                        0xffffff
                    },
                    win32::DT_CENTER | flags,
                );
            }
            Kind::Button | Kind::Combo => {
                let fill = if pressed {
                    p.accent_pressed
                } else if hover {
                    p.surface_hover
                } else {
                    p.surface_high
                };
                style::rounded(hdc, &ctrl.rect, fill, p.border, s(4));
                let mut r = style::inset(ctrl.rect, s(8), 0, s(8), 0);
                let display = if ctrl.id == ids::IDC_HOTKEY_CLEAN && state.capturing_hotkey {
                    "…".into()
                } else if ctrl.label.is_empty() {
                    ctrl.value.clone()
                } else {
                    if ctrl.value.is_empty() {
                        ctrl.label.clone()
                    } else {
                        format!("{}: {}", ctrl.label.trim_end_matches(':'), ctrl.value)
                    }
                };
                style::text(
                    hdc,
                    &display,
                    &mut r,
                    state.fonts[0],
                    if ctrl.value.is_empty() {
                        p.text
                    } else {
                        p.text_muted
                    },
                    win32::DT_LEFT | flags,
                );
            }
            Kind::Edit => {
                let focused = state.editing == Some(ctrl.id);
                let bg = if focused {
                    p.surface_hover
                } else {
                    p.surface_high
                };
                style::rounded(
                    hdc,
                    &ctrl.rect,
                    bg,
                    if focused { p.accent } else { p.border },
                    s(4),
                );
                let mut display = if focused {
                    format!("{}│", state.edit_buffer)
                } else {
                    ctrl.value.clone()
                };
                if !ctrl.label.is_empty() {
                    display = format!("{}  {}", ctrl.label, display);
                }
                let mut r = style::inset(ctrl.rect, s(8), 0, s(8), 0);
                style::text(
                    hdc,
                    &display,
                    &mut r,
                    state.fonts[0],
                    p.text,
                    win32::DT_CENTER | flags,
                );
            }
        }
    }
    // Footer buttons
    let btn_style = |r: RECT, label: &str, hover: bool, pressed: bool, primary: bool| {
        let color = if pressed {
            p.accent_pressed
        } else if hover {
            p.accent_hover
        } else if primary {
            p.accent
        } else {
            p.surface_high
        };
        let fg = if primary { p.accent_text } else { p.text_muted };
        style::rounded(hdc, &r, color, if primary { color } else { p.border }, s(6));
        let mut rr = r;
        style::text(
            hdc,
            label,
            &mut rr,
            state.fonts[1],
            fg,
            win32::DT_CENTER | flags,
        );
    };
    btn_style(
        reset,
        locale::extras()[2],
        state.hover == Some(Zone::Reset),
        state.pressed == Some(Zone::Reset),
        false,
    );
    btn_style(
        close,
        &locale::get_string(ids::IDS_CLOSE),
        state.hover == Some(Zone::Close),
        state.pressed == Some(Zone::Close),
        true,
    );
}

fn find_control(controls: &[Ctrl], x: i32, y: i32) -> Option<Zone> {
    controls
        .iter()
        .rev()
        .find(|c| style::hit(&c.rect, x, y))
        .map(|c| c.zone)
}

fn settings_hit(hwnd: HWND, x: i32, y: i32, down: bool) {
    let client = style::client_rect(hwnd);
    let dpi = STATE.with(|c| c.borrow().as_ref().map(|s| s.dpi).unwrap_or(96));
    let (_, tabs, _, reset, close) = settings_layout(&client, dpi);
    let zone = tabs
        .iter()
        .enumerate()
        .find(|(_, r)| style::hit(r, x, y))
        .map(|(i, _)| Zone::Tab(i))
        .or_else(|| {
            if style::hit(&reset, x, y) {
                Some(Zone::Reset)
            } else {
                None
            }
        })
        .or_else(|| {
            if style::hit(&close, x, y) {
                Some(Zone::Close)
            } else {
                None
            }
        })
        .or_else(|| {
            STATE.with(|c| {
                c.borrow()
                    .as_ref()
                    .and_then(|s| find_control(&s.controls, x, y))
            })
        });
    if down {
        STATE.with(|c| {
            if let Some(s) = c.borrow_mut().as_mut() {
                s.pressed = zone;
            }
        });
        unsafe {
            win32::InvalidateRect(hwnd, std::ptr::null(), win32::FALSE);
        }
    } else if let Some(z) = zone {
        if STATE.with(|c| c.borrow().as_ref().is_some_and(|s| s.pressed == zone)) {
            handle_settings_zone(hwnd, z);
        }
    }
}

fn handle_settings_zone(hwnd: HWND, zone: Zone) {
    STATE.with(|c| {
        if let Some(s) = c.borrow_mut().as_mut() {
            s.controls.clear();
            s.editing = None;
            s.capturing_hotkey = false;
        }
    });
    match zone {
        Zone::Tab(i) => STATE.with(|c| {
            if let Some(s) = c.borrow_mut().as_mut() {
                s.page = i;
                s.editing = None;
                s.controls.clear();
            }
        }),
        Zone::Close => unsafe {
            win32::DestroyWindow(hwnd);
            return;
        },
        Zone::Reset => {
            if message_box(
                hwnd,
                &locale::get_string(ids::IDS_QUESTION_RESET),
                "Mem Reduct",
                4 | 32,
            ) != 6
            {
                return;
            }
            for key in [
                "AutoreductValue",
                "AutoreductIntervalValue",
                "AutoreductEnable",
                "AutoreductIntervalEnable",
                "TrayLevelDanger",
                "TrayLevelWarning",
                "IsNotificationsSound",
                "ReductMask2",
                "IsAllowStandbyListCleanup",
                "IsShowReductConfirmation",
                "IsShowWarningConfirmation",
                "BalloonCleanResults",
                "LogCleanResults",
                "TrayFont",
                "TrayUseAntialiasing",
                "TrayColorText",
                "TrayColorBg",
                "TrayUseTransparency",
                "TrayShowBorder",
                "TrayRoundCorners",
                "TrayChangeBg",
                "TrayColorDanger",
                "TrayColorWarning",
                "AlwaysOnTop",
                "IsStartMinimized",
                "CheckUpdates",
                "ElevateOnStart",
                "LastUpdateCheck",
                "HotkeyCleanEnable",
                "HotkeyClean",
                "TrayActionDc",
                "TrayActionMc",
                "Language",
                "ThemeAccent",
                "UseDarkTheme",
            ] {
                config::delete_key(key);
            }
            locale::init();
            update_theme();
            refresh_tray_icon();
            unsafe {
                win32::SetWindowPos(
                    main_hwnd(),
                    win32::HWND_NOTOPMOST,
                    0,
                    0,
                    0,
                    0,
                    win32::SWP_NOMOVE | win32::SWP_NOSIZE,
                );
            }
            invalidate_main();
            hotkey_init(main_hwnd());
        }
        Zone::Language => unsafe {
            let menu = win32::CreatePopupMenu();
            populate_languages(menu);
            let mut pt = win32::POINT { x: 0, y: 0 };
            win32::GetCursorPos(&mut pt);
            let id = win32::TrackPopupMenu(
                menu,
                win32::TPM_RETURNCMD,
                pt.x,
                pt.y,
                0,
                hwnd,
                std::ptr::null(),
            );
            win32::DestroyMenu(menu);
            if id >= ids::IDX_LANGUAGE {
                choose_language((id - ids::IDX_LANGUAGE) as usize);
            }
        },
        Zone::Accent(i) => {
            config::set_ulong("ThemeAccent", style::ACCENTS[i]);
            update_theme();
        }
        Zone::Color(i) => {
            let (key, default) = match i {
                0 => ("TrayColorText", ids::TRAY_COLOR_TEXT),
                1 => ("TrayColorBg", ids::TRAY_COLOR_BG),
                2 => ("TrayColorWarning", ids::TRAY_COLOR_WARNING),
                4 => ("ThemeAccent", DARK.accent),
                _ => ("TrayColorDanger", ids::TRAY_COLOR_DANGER),
            };
            let mut custom = vec![
                ids::TRAY_COLOR_DANGER,
                ids::TRAY_COLOR_WARNING,
                ids::TRAY_COLOR_BG,
                ids::TRAY_COLOR_TEXT,
            ];
            custom.extend([0u32; 12]);
            let mut cc = win32::CHOOSECOLORW {
                l_struct_size: std::mem::size_of::<win32::CHOOSECOLORW>() as u32,
                hwnd_owner: hwnd,
                h_instance: std::ptr::null_mut(),
                rgb_result: config::get_ulong(key, default),
                lp_cust_colors: custom.as_mut_ptr(),
                flags: win32::CC_RGBINIT | win32::CC_FULLOPEN,
                cust_data: 0,
                lp_template: std::ptr::null_mut(),
                lp_hook: None,
            };
            unsafe {
                if win32::ChooseColorW(&mut cc) != win32::FALSE {
                    config::set_ulong(key, cc.rgb_result);
                    if i == 4 {
                        update_theme();
                    } else {
                        refresh_tray_icon();
                    }
                }
            }
        }
        Zone::Font => {
            let dpi = STATE.with(|c| c.borrow().as_ref().map(|s| s.dpi).unwrap_or(96));
            let mut font = crate::tray::font_init_for_dialog(dpi);
            let mut cf = win32::CHOOSEFONTW {
                l_struct_size: std::mem::size_of::<win32::CHOOSEFONTW>() as u32,
                hwnd_owner: hwnd,
                h_dc: std::ptr::null_mut(),
                lp_log_font: &mut font,
                flags: win32::CF_INITTOLOGFONTSTRUCT
                    | win32::CF_FORCEFONTEXIST
                    | win32::CF_SCREENFONTS,
                point_size: 0,
                rgb_colors: 0,
                cust_data: 0,
                style: std::ptr::null_mut(),
                font_type: 0,
                padding: 0,
                min_size: 0,
                max_size: 0,
                lp_hook: None,
                h_instance: std::ptr::null_mut(),
                lp_template_name: std::ptr::null(),
            };
            unsafe {
                if win32::ChooseFontW(&mut cf) != win32::FALSE {
                    let face = win32::from_wide(&font.lf_face_name);
                    let pt = (-font.lf_height as i64 * 72 / dpi as i64).max(1);
                    config::set_string("TrayFont", &format!("{face};{pt};{}", font.lf_weight));
                    refresh_tray_icon();
                }
            }
        }
        Zone::Number(id, delta) => {
            let (key, min, max) = number_key(id);
            if key.is_empty() {
                return;
            }
            let value =
                (number_value(id) as i64 + delta as i64).clamp(min as i64, max as i64) as u32;
            config::set_ulong(key, value);
        }
        Zone::Combo(id, _) => {
            let key = if id == ids::IDC_TRAYACTIONSC {
                "TrayActionDc"
            } else {
                "TrayActionMc"
            };
            let current =
                config::get_long(key, if key == "TrayActionMc" { 1 } else { 0 }).clamp(0, 2);
            config::set_long(key, (current + 1) % 3);
        }
        Zone::Control(id) => {
            match id {
                ids::IDC_ALWAYSONTOP_CHK => {
                    handle_main_command(main_hwnd(), ids::IDM_ALWAYSONTOP_CHK)
                }
                ids::IDC_STARTMINIMIZED_CHK => config::set_bool(
                    "IsStartMinimized",
                    !config::get_bool("IsStartMinimized", false),
                ),
                ids::IDC_REDUCTCONFIRMATION_CHK => config::set_bool(
                    "IsShowReductConfirmation",
                    !config::get_bool("IsShowReductConfirmation", true),
                ),
                ids::IDC_SKIPUACWARNING_CHK => {
                    config::invert_bool("ElevateOnStart", false);
                }
                ids::IDC_AUTO_UPDATE => toggle_updates(),
                ids::IDM_CHECKUPDATES => open_releases(),
                ids::IDC_LOADONSTARTUP_CHK => crate::system::toggle_autorun(),
                ids::IDC_AUTOREDUCTENABLE_CHK => config::set_bool(
                    "AutoreductEnable",
                    !config::get_bool("AutoreductEnable", false),
                ),
                ids::IDC_AUTOREDUCTINTERVALENABLE_CHK => config::set_bool(
                    "AutoreductIntervalEnable",
                    !config::get_bool("AutoreductIntervalEnable", false),
                ),
                ids::IDC_HOTKEY_CLEAN_CHK => {
                    config::set_bool(
                        "HotkeyCleanEnable",
                        !config::get_bool("HotkeyCleanEnable", false),
                    );
                    hotkey_init(main_hwnd());
                }
                ids::IDC_HOTKEY_CLEAN => STATE.with(|c| {
                    if let Some(s) = c.borrow_mut().as_mut() {
                        s.capturing_hotkey = true;
                    }
                }),
                ids::IDC_SHOW_CLEAN_RESULT_CHK => config::set_bool(
                    "BalloonCleanResults",
                    !config::get_bool("BalloonCleanResults", true),
                ),
                ids::IDC_NOTIFICATIONSOUND_CHK => config::set_bool(
                    "IsNotificationsSound",
                    !config::get_bool("IsNotificationsSound", true),
                ),
                ids::IDC_TRAYUSETRANSPARENCY_CHK => config::set_bool(
                    "TrayUseTransparency",
                    !config::get_bool("TrayUseTransparency", false),
                ),
                ids::IDC_TRAYSHOWBORDER_CHK => {
                    config::set_bool("TrayShowBorder", !config::get_bool("TrayShowBorder", false))
                }
                ids::IDC_TRAYROUNDCORNERS_CHK => config::set_bool(
                    "TrayRoundCorners",
                    !config::get_bool("TrayRoundCorners", false),
                ),
                ids::IDC_TRAYCHANGEBG_CHK => {
                    config::set_bool("TrayChangeBg", !config::get_bool("TrayChangeBg", true))
                }
                ids::IDC_TRAYUSEANTIALIASING_CHK => config::set_bool(
                    "TrayUseAntialiasing",
                    !config::get_bool("TrayUseAntialiasing", false),
                ),
                ids::IDC_ALLOWSTANDBYLISTCLEANUP_CHK => config::set_bool(
                    "IsAllowStandbyListCleanup",
                    !config::get_bool("IsAllowStandbyListCleanup", false),
                ),
                ids::IDC_LOGRESULTS_CHK => config::set_bool(
                    "LogCleanResults",
                    !config::get_bool("LogCleanResults", false),
                ),
                ids::IDC_USEDARKTHEME_CHK => {
                    let dark = !config::get_bool("UseDarkTheme", true);
                    config::set_bool("UseDarkTheme", dark);
                    update_theme();
                    invalidate_main();
                }
                i if (ids::IDC_REGION_BASE..ids::IDC_REGION_BASE + 8).contains(&i) => {
                    let index = (i - ids::IDC_REGION_BASE) as usize;
                    if let Some((mid, _, _)) = region_menu_items().get(index) {
                        handle_region_toggle(hwnd, *mid);
                    }
                }
                ids::IDC_TRAYLEVELWARNING
                | ids::IDC_TRAYLEVELWARNING_CTRL
                | ids::IDC_TRAYLEVELDANGER
                | ids::IDC_TRAYLEVELDANGER_CTRL
                | ids::IDC_AUTOREDUCTVALUE
                | ids::IDC_AUTOREDUCTVALUE_CTRL
                | ids::IDC_AUTOREDUCTINTERVALVALUE
                | ids::IDC_AUTOREDUCTINTERVALVALUE_CTRL => {
                    STATE.with(|c| {
                        if let Some(s) = c.borrow_mut().as_mut() {
                            s.editing = Some(id);
                            s.edit_buffer = number_value(id).to_string();
                        }
                    });
                }
                _ => {}
            }
            if id != ids::IDC_HOTKEY_CLEAN {
                refresh_tray_icon();
            }
        }
        _ => {}
    }
    unsafe {
        win32::InvalidateRect(hwnd, std::ptr::null(), win32::FALSE);
    }
}

fn number_value(id: i32) -> u32 {
    match number_key(id).0 {
        "AutoreductValue" => config::limit_value(),
        "AutoreductIntervalValue" => config::interval_value(),
        "TrayLevelDanger" => config::danger_value(),
        _ => config::warning_value(),
    }
}
fn number_key(id: i32) -> (&'static str, u32, u32) {
    match id {
        ids::IDC_AUTOREDUCTVALUE | ids::IDC_AUTOREDUCTVALUE_CTRL => ("AutoreductValue", 0, 100),
        ids::IDC_AUTOREDUCTINTERVALVALUE | ids::IDC_AUTOREDUCTINTERVALVALUE_CTRL => {
            ("AutoreductIntervalValue", 1, 1440)
        }
        ids::IDC_TRAYLEVELWARNING | ids::IDC_TRAYLEVELWARNING_CTRL => ("TrayLevelWarning", 0, 100),
        ids::IDC_TRAYLEVELDANGER | ids::IDC_TRAYLEVELDANGER_CTRL => ("TrayLevelDanger", 0, 100),
        _ => ("", 0, 0),
    }
}

fn main_hwnd() -> HWND {
    STATE.with(|c| {
        c.borrow()
            .as_ref()
            .map(|s| s.hwnd)
            .unwrap_or(std::ptr::null_mut())
    })
}

fn refresh_tray_icon() {
    STATE.with(|c| {
        let mut state = c.borrow_mut();
        if let Some(state) = state.as_mut() {
            let dpi = state.dpi;
            let percent = state.tray.ms_prev;
            tray::init(&mut state.tray, dpi);
            tray::create_icon(&mut state.tray, percent);
            let hwnd = state.hwnd;
            let info = state.info;
            let tooltip = format!(
                "{}: {:.1}%\r\n{}: {:.1}%\r\n{}: {:.1}%",
                locale::get_string(ids::IDS_GROUP_1),
                info.physical_memory.percent_f,
                locale::get_string(ids::IDS_GROUP_2),
                info.page_file.percent_f,
                locale::get_string(ids::IDS_GROUP_3),
                info.system_cache.percent_f,
            );
            tray::set_icon(hwnd, &mut state.tray, &tooltip);
            state.last_tip = tooltip;
            state.tip_tick = unsafe { win32::GetTickCount64() };
        }
    });
    invalidate_main();
}

pub unsafe extern "system" fn settings_proc(
    hwnd: HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match msg {
        win32::WM_ERASEBKGND => {
            let rect = style::client_rect(hwnd);
            let p = STATE.with(|c| c.borrow().as_ref().map(|s| s.palette()).unwrap_or(DARK));
            style::fill(wparam as HDC, &rect, p.bg);
            1
        }
        win32::WM_PAINT => {
            let mut paint = win32::PAINTSTRUCT::default();
            let hdc = win32::BeginPaint(hwnd, &mut paint);
            if !hdc.is_null() {
                STATE.with(|c| {
                    if let Some(s) = c.borrow_mut().as_mut() {
                        let r = style::client_rect(hwnd);
                        s.ensure_buffer(r.right, r.bottom);
                        if !s.mem_bitmap.is_null() {
                            let old = win32::SelectObject(s.mem_dc, s.mem_bitmap);
                            paint_settings(hwnd, s.mem_dc, s);
                            win32::BitBlt(
                                hdc,
                                0,
                                0,
                                r.right,
                                r.bottom,
                                s.mem_dc,
                                0,
                                0,
                                win32::SRCCOPY,
                            );
                            win32::SelectObject(s.mem_dc, old);
                        } else {
                            paint_settings(hwnd, hdc, s);
                        }
                    }
                });
                win32::EndPaint(hwnd, &paint);
            }
            0
        }
        win32::WM_LBUTTONDOWN => {
            settings_hit(
                hwnd,
                (lparam & 0xFFFF) as i32,
                ((lparam >> 16) & 0xFFFF) as i32,
                true,
            );
            0
        }
        win32::WM_LBUTTONUP => {
            settings_hit(
                hwnd,
                (lparam & 0xFFFF) as i32,
                ((lparam >> 16) & 0xFFFF) as i32,
                false,
            );
            STATE.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    s.pressed = None;
                }
            });
            0
        }
        0x02a3 => {
            STATE.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    s.hover = None;
                    s.pressed = None;
                }
            });
            win32::InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        win32::WM_MOUSEMOVE => {
            win32::TrackMouseEvent(&mut win32::MouseTracking {
                size: std::mem::size_of::<win32::MouseTracking>() as u32,
                flags: 2,
                hwnd,
                time: 0,
            });
            let x = (lparam & 0xFFFF) as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i32;
            let client = style::client_rect(hwnd);
            let dpi = STATE.with(|c| c.borrow().as_ref().map(|s| s.dpi).unwrap_or(96));
            let (_, tabs, _, reset, close) = settings_layout(&client, dpi);
            let zone = tabs
                .iter()
                .enumerate()
                .find(|(_, r)| style::hit(r, x, y))
                .map(|(i, _)| Zone::Tab(i))
                .or_else(|| {
                    if style::hit(&reset, x, y) {
                        Some(Zone::Reset)
                    } else {
                        None
                    }
                })
                .or_else(|| {
                    if style::hit(&close, x, y) {
                        Some(Zone::Close)
                    } else {
                        None
                    }
                })
                .or_else(|| {
                    STATE.with(|c| {
                        c.borrow()
                            .as_ref()
                            .and_then(|s| find_control(&s.controls, x, y))
                    })
                });
            STATE.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    if s.hover != zone {
                        s.hover = zone;
                        win32::InvalidateRect(hwnd, std::ptr::null(), win32::FALSE);
                    }
                }
            });
            0
        }
        win32::WM_CHAR => {
            let ch = (wparam & 0xFFFF) as u16;
            let editing = STATE.with(|c| c.borrow().as_ref().and_then(|s| s.editing));
            if let Some(id) = editing {
                let (key, min, max) = number_key(id);
                let mut buf = STATE.with(|c| {
                    c.borrow()
                        .as_ref()
                        .map(|s| s.edit_buffer.clone())
                        .unwrap_or_default()
                });
                if ch == 13 {
                    if let Ok(v) = buf.parse::<i64>() {
                        config::set_ulong(key, v.clamp(min as i64, max as i64) as u32);
                    }
                    STATE.with(|c| {
                        if let Some(s) = c.borrow_mut().as_mut() {
                            s.editing = None;
                            s.controls.clear();
                        }
                    });
                } else if ch == 8 {
                    buf.pop();
                    STATE.with(|c| {
                        if let Some(s) = c.borrow_mut().as_mut() {
                            s.edit_buffer = buf;
                        }
                    });
                } else if (48..=57).contains(&ch) && buf.len() < 5 {
                    buf.push(ch as u8 as char);
                    STATE.with(|c| {
                        if let Some(s) = c.borrow_mut().as_mut() {
                            s.edit_buffer = buf;
                        }
                    });
                }
                win32::InvalidateRect(hwnd, std::ptr::null(), win32::FALSE);
            }
            0
        }
        win32::WM_KEYDOWN => {
            let capturing = STATE.with(|c| {
                c.borrow()
                    .as_ref()
                    .map(|s| s.capturing_hotkey)
                    .unwrap_or(false)
            });
            if capturing {
                let vk = (wparam & 0xFF) as u8;
                if vk == 27 {
                    STATE.with(|c| {
                        if let Some(s) = c.borrow_mut().as_mut() {
                            s.capturing_hotkey = false;
                        }
                    });
                    win32::InvalidateRect(hwnd, std::ptr::null(), 0);
                    return 0;
                }
                if !matches!(vk, 0 | 16..=18) {
                    let mut modifiers = 0u8;
                    if unsafe { win32::GetAsyncKeyState(win32::VK_CONTROL as i32) } < 0 {
                        modifiers |= win32::HOTKEYF_CONTROL;
                    }
                    if unsafe { win32::GetAsyncKeyState(win32::VK_MENU as i32) } < 0 {
                        modifiers |= win32::HOTKEYF_ALT;
                    }
                    if unsafe { win32::GetAsyncKeyState(win32::VK_SHIFT as i32) } < 0 {
                        modifiers |= win32::HOTKEYF_SHIFT;
                    }
                    config::set_long("HotkeyClean", util::make_word(vk, modifiers) as i64);
                    config::set_bool("HotkeyCleanEnable", true);
                    STATE.with(|c| {
                        if let Some(s) = c.borrow_mut().as_mut() {
                            s.capturing_hotkey = false;
                            s.controls.clear();
                        }
                    });
                    hotkey_init(main_hwnd());
                    win32::InvalidateRect(hwnd, std::ptr::null(), win32::FALSE);
                }
                return 0;
            }
            win32::DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        win32::WM_CLOSE => {
            unsafe { win32::DestroyWindow(hwnd) };
            0
        }
        win32::WM_DESTROY => {
            STATE.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    s.settings_hwnd = std::ptr::null_mut();
                    s.editing = None;
                    s.controls.clear();
                    s.capturing_hotkey = false;
                    s.controls.clear();
                }
            });
            0
        }
        _ => win32::DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn open_settings(parent: HWND) {
    let existing = STATE.with(|c| {
        c.borrow()
            .as_ref()
            .and_then(|s| (!s.settings_hwnd.is_null()).then_some(s.settings_hwnd))
    });
    if let Some(hwnd) = existing {
        unsafe { win32::SetForegroundWindow(hwnd) };
        return;
    }
    unsafe {
        let class = win32::wide("MemReductSettings");
        let wnd = win32::WNDCLASSEXW {
            cb_size: std::mem::size_of::<win32::WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(settings_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: std::ptr::null_mut(),
            h_icon: app_icon(),
            h_cursor: win32::LoadCursorW(std::ptr::null_mut(), win32::IDC_ARROW),
            hbr_background: win32::GetStockObject(win32::COLOR_WINDOW),
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class.as_ptr(),
            h_icon_sm: app_icon(),
        };
        win32::RegisterClassExW(&wnd);
        let dpi = STATE.with(|c| c.borrow().as_ref().map(|s| s.dpi).unwrap_or(96));
        let title = win32::wide(&locale::get_string(ids::IDS_SETTINGS));
        let hwnd = win32::CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            win32::WS_POPUPWINDOW | win32::WS_CAPTION | win32::WS_SYSMENU,
            center(style::scale(620, dpi), style::scale(554, dpi)).0,
            center(style::scale(620, dpi), style::scale(554, dpi)).1,
            style::scale(620, dpi),
            style::scale(554, dpi),
            parent,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if !hwnd.is_null() {
            STATE.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    s.settings_hwnd = hwnd;
                    s.controls.clear();
                }
            });
            apply_caption(hwnd);
            win32::ShowWindow(hwnd, win32::SW_SHOWNORMAL);
            win32::SetForegroundWindow(hwnd);
        }
    }
}

// ---------------------------------------------------------------------------
// Confirmation dialog
// ---------------------------------------------------------------------------

fn confirm_layout(client: &RECT, dpi: u32) -> (RECT, RECT, RECT, RECT) {
    let s = |v| style::scale(v, dpi);
    let m = s(style::SP_4);
    let flag = RECT {
        left: m,
        top: client.bottom - m - s(34),
        right: m + s(180),
        bottom: client.bottom - m,
    };
    let yes = RECT {
        left: client.right - m - s(180),
        top: flag.top,
        right: client.right - m - s(90),
        bottom: flag.bottom,
    };
    let no = RECT {
        left: client.right - m - s(84),
        top: flag.top,
        right: client.right - m,
        bottom: flag.bottom,
    };
    let message = RECT {
        left: m,
        top: m,
        right: client.right - m,
        bottom: flag.top - s(8),
    };
    (message, flag, yes, no)
}

pub unsafe extern "system" fn confirm_proc(
    hwnd: HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let dpi = win32::GetDpiForWindow(hwnd);
    let p = style::palette();
    let flags = win32::DT_SINGLELINE | win32::DT_VCENTER | win32::DT_NOPREFIX;
    match msg {
        win32::WM_ERASEBKGND => {
            style::fill(wparam as HDC, &style::client_rect(hwnd), p.bg);
            1
        }
        win32::WM_PAINT => {
            let mut paint = win32::PAINTSTRUCT::default();
            let hdc = win32::BeginPaint(hwnd, &mut paint);
            if !hdc.is_null() {
                let client = style::client_rect(hwnd);
                let (message, flag, yes, no) = confirm_layout(&client, dpi);
                let s = |v| style::scale(v, dpi);
                style::fill(hdc, &client, p.bg);
                style::rounded(
                    hdc,
                    &style::inset(client, s(1), s(1), s(1), s(1)),
                    p.surface,
                    p.border,
                    s(8),
                );
                let f = style::font(dpi, 9, false);
                let fb = style::font(dpi, 9, true);
                let ru = locale::is_ru();
                let mut msg_rect = message;
                style::text(
                    hdc,
                    &CONFIRM.with(|c| c.borrow().message.clone()),
                    &mut msg_rect,
                    f,
                    p.text,
                    win32::DT_LEFT | win32::DT_WORDBREAK | win32::DT_NOPREFIX,
                );
                let state = CONFIRM.with(|c| c.borrow().dont_ask);
                let box_r = RECT {
                    left: flag.left + s(4),
                    top: flag.top + s(8),
                    right: flag.left + s(4) + s(18),
                    bottom: flag.top + s(8) + s(18),
                };
                style::rounded(
                    hdc,
                    &box_r,
                    if state { p.accent } else { p.surface_high },
                    if state { p.accent } else { p.border },
                    s(4),
                );
                if state {
                    style::line(
                        hdc,
                        box_r.left + s(4),
                        box_r.top + s(9),
                        box_r.left + s(7),
                        box_r.bottom - s(5),
                        p.accent_text,
                    );
                    style::line(
                        hdc,
                        box_r.left + s(7),
                        box_r.bottom - s(5),
                        box_r.right - s(4),
                        box_r.top + s(5),
                        p.accent_text,
                    );
                }
                let mut lbl = RECT {
                    left: box_r.right + s(8),
                    top: flag.top,
                    right: flag.right,
                    bottom: flag.bottom,
                };
                style::text(
                    hdc,
                    locale::extras()[4],
                    &mut lbl,
                    f,
                    p.text_muted,
                    win32::DT_LEFT | flags,
                );
                let mut yr = yes;
                style::rounded(hdc, &yes, p.accent, p.accent, s(6));
                style::text(
                    hdc,
                    if ru { "Да" } else { "OK" },
                    &mut yr,
                    fb,
                    p.accent_text,
                    win32::DT_CENTER | flags,
                );
                let mut nr = no;
                style::rounded(hdc, &no, p.surface_high, p.border, s(6));
                style::text(
                    hdc,
                    &if ru {
                        "Нет".to_string()
                    } else {
                        locale::get_string(ids::IDS_CLOSE)
                    },
                    &mut nr,
                    fb,
                    p.text_muted,
                    win32::DT_CENTER | flags,
                );
                win32::DeleteObject(f);
                win32::DeleteObject(fb);
                win32::EndPaint(hwnd, &paint);
            }
            0
        }
        win32::WM_LBUTTONDOWN | win32::WM_LBUTTONUP => {
            if msg == win32::WM_LBUTTONUP {
                let x = (lparam & 0xFFFF) as i32;
                let y = ((lparam >> 16) & 0xFFFF) as i32;
                let (_, flag, yes, no) = confirm_layout(&style::client_rect(hwnd), dpi);
                if style::hit(&flag, x, y) {
                    CONFIRM.with(|c| {
                        let mut d = c.borrow_mut();
                        d.dont_ask = !d.dont_ask;
                    });
                    win32::InvalidateRect(hwnd, std::ptr::null(), 0);
                } else if style::hit(&yes, x, y) {
                    CONFIRM.with(|c| c.borrow_mut().result = true);
                    win32::DestroyWindow(hwnd);
                } else if style::hit(&no, x, y) {
                    win32::DestroyWindow(hwnd);
                }
            }
            0
        }
        win32::WM_KEYDOWN => {
            let vk = wparam & 0xFF;
            if vk == 0x1B {
                win32::DestroyWindow(hwnd);
            }
            // Esc
            else if vk == b'Y' as usize || vk == 13 {
                CONFIRM.with(|c| c.borrow_mut().result = true);
                win32::DestroyWindow(hwnd);
            } else if vk == b'N' as usize {
                win32::DestroyWindow(hwnd);
            }
            0
        }
        win32::WM_DESTROY => {
            let dont_ask = CONFIRM.with(|c| c.borrow().dont_ask);
            let key = CONFIRM.with(|c| c.borrow().key.clone());
            if dont_ask && CONFIRM.with(|c| c.borrow().result) && !key.is_empty() {
                config::set_bool(&key, false);
            }
            0
        }
        _ => win32::DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------------------------------------------------------------------------
// Main window message handling
// ---------------------------------------------------------------------------

fn handle_region_toggle(hwnd: HWND, id: i32) {
    if let Some((_, bit, _)) = region_menu_items().iter().find(|(mid, _, _)| *mid == id) {
        let mask = config::mask();
        if (mask & bit) == 0
            && (bit & ids::REDUCT_MASK_FREEZES) != 0
            && !confirm_dialog(
                hwnd,
                &locale::get_string(ids::IDS_QUESTION_WARNING),
                "IsShowWarningConfirmation",
            )
        {
            return;
        }
        let new_mask = if (mask & bit) != 0 {
            mask & !bit
        } else {
            mask | bit
        };
        config::set_ulong("ReductMask2", new_mask);
    }
}

fn clean_mask_from_command(id: i32) -> Option<u32> {
    match id {
        ids::IDM_CLEAN_QUICK => Some(ids::REDUCT_MASK_QUICK),
        ids::IDM_CLEAN_WORKINGSET => Some(ids::REDUCT_WORKINGSET),
        ids::IDM_CLEAN_SYSTEMFILECACHE => Some(ids::REDUCT_SYSTEMFILECACHE),
        ids::IDM_CLEAN_MODIFIEDFILECACHE => Some(ids::REDUCT_MODIFIEDFILECACHE),
        ids::IDM_CLEAN_MODIFIEDLIST => Some(ids::REDUCT_MODIFIEDLIST),
        ids::IDM_CLEAN_STANDBYLIST => Some(ids::REDUCT_STANDBYLIST),
        ids::IDM_CLEAN_STANDBYLISTPRIORITY0 => Some(ids::REDUCT_STANDBYPRIORITY0LIST),
        ids::IDM_CLEAN_REGISTRYCACHE => Some(ids::REDUCT_REGISTRYCACHE),
        ids::IDM_CLEAN_COMBINEMEMORYLISTS => Some(ids::REDUCT_COMBINEMEMORYLISTS),
        _ => None,
    }
}

fn open_releases() {
    if let Some(repo) = crate::updates::repository() {
        web_open(&format!("https://github.com/{repo}/releases/latest"));
    }
}
fn toggle_updates() {
    if crate::updates::repository().is_none() {
        config::set_bool("CheckUpdates", false);
        crate::updates::check(main_hwnd(), true);
        return;
    }
    if config::invert_bool("CheckUpdates", false) {
        crate::updates::check(main_hwnd(), true);
    }
}
fn update_result(hwnd: HWND) {
    let hwnd = STATE.with(|c| {
        c.borrow()
            .as_ref()
            .map(|s| s.settings_hwnd)
            .filter(|h| !h.is_null())
            .unwrap_or(hwnd)
    });
    use crate::updates::{self, Outcome};
    let Some((result, manual)) = updates::take() else {
        return;
    };
    let caption = locale::get_string(ids::IDS_CHECKUPDATES);
    let text = match result {
        Outcome::New(tag) => {
            if let Some(repo) = updates::repository() {
                let url = format!("https://github.com/{repo}/releases/tag/v.{tag}");
                if message_box(
                    hwnd,
                    &format!(
                        "Mem Reduct Rust {} → {}\n{}\n{}",
                        env!("CARGO_PKG_VERSION"),
                        tag,
                        locale::messages()[3],
                        repo
                    ),
                    &caption,
                    4 | 32,
                ) == 6
                {
                    web_open(&url);
                }
            }
            return;
        }
        Outcome::Unavailable => locale::messages()[2].to_owned(),
        Outcome::Error => locale::get_string(ids::IDS_UPDATE_ERROR),
        Outcome::Current => locale::get_string(ids::IDS_UPDATE_NO),
    };
    if manual {
        message_box(hwnd, &text, &caption, win32::MB_ICONINFORMATION);
    }
}
fn handle_main_command(hwnd: HWND, id: i32) {
    let menu = unsafe { win32::GetMenu(hwnd) };
    match id {
        ids::IDM_ALWAYSONTOP_CHK => {
            let new = config::invert_bool("AlwaysOnTop", false);
            checked_menu(menu, id, new);
            unsafe {
                win32::SetWindowPos(
                    hwnd,
                    if new {
                        win32::HWND_TOPMOST
                    } else {
                        win32::HWND_NOTOPMOST
                    },
                    0,
                    0,
                    0,
                    0,
                    win32::SWP_NOMOVE | win32::SWP_NOSIZE | win32::SWP_NOZORDER,
                );
            }
        }
        ids::IDM_STARTMINIMIZED_CHK => {
            checked_menu(menu, id, config::invert_bool("IsStartMinimized", false))
        }
        ids::IDM_REDUCTCONFIRMATION_CHK => checked_menu(
            menu,
            id,
            config::invert_bool("IsShowReductConfirmation", true),
        ),
        ids::IDM_LOADONSTARTUP_CHK => crate::system::toggle_autorun(),
        ids::IDM_USEDARKTHEME => {
            let dark = !config::get_bool("UseDarkTheme", true);
            config::set_bool("UseDarkTheme", dark);
            update_theme();
            invalidate_main();
            checked_menu(menu, id, dark);
            invalidate_main();
        }
        ids::IDM_SKIPUACWARNING_CHK => {
            config::invert_bool("ElevateOnStart", false);
        }
        ids::IDM_AUTO_UPDATE => toggle_updates(),
        ids::IDM_TRAY_DISABLE_1 | ids::IDM_TRAY_DISABLE_LIMIT => {
            config::set_bool("AutoreductEnable", false);
        }
        ids::IDM_TRAY_DISABLE_2 | ids::IDM_TRAY_DISABLE_INTERVAL => {
            config::set_bool("AutoreductIntervalEnable", false);
        }
        ids::IDM_WORKINGSET_CHK
        | ids::IDM_SYSTEMFILECACHE_CHK
        | ids::IDM_MODIFIEDFILECACHE_CHK
        | ids::IDM_MODIFIEDLIST_CHK
        | ids::IDM_STANDBYLIST_CHK
        | ids::IDM_STANDBYLISTPRIORITY0_CHK
        | ids::IDM_REGISTRYCACHE_CHK
        | ids::IDM_COMBINEMEMORYLISTS_CHK => handle_region_toggle(hwnd, id),
        ids::IDM_SETTINGS | ids::IDM_TRAY_SETTINGS => open_settings(hwnd),
        ids::IDM_EXIT | ids::IDM_TRAY_EXIT => unsafe {
            win32::DestroyWindow(hwnd);
        },
        ids::IDCANCEL | ids::IDM_TRAY_SHOW => show_hide_window(hwnd),
        ids::IDOK | ids::IDC_CLEAN | ids::IDM_TRAY_CLEAN => {
            start_cleanup(hwnd, CleanupSource::Manual, 0)
        }
        ids::IDM_CHECKUPDATES => open_releases(),
        ids::IDM_ABOUT | ids::IDM_TRAY_ABOUT => {
            message_box(
                hwnd,
                &format!(
                    "Mem Reduct Rust {}\r\n\r\n{}\r\n{}\r\n\r\nGNU GPL v3",
                    env!("CARGO_PKG_VERSION"),
                    if locale::is_ru() {
                        "Автор оригинала — Henry++ (2011–2026)"
                    } else {
                        "Original author — Henry++ (2011–2026)"
                    },
                    if locale::is_ru() {
                        "Переписано на Rust — hikiasi"
                    } else {
                        "Rewritten in Rust by hikiasi"
                    }
                ),
                "Mem Reduct",
                win32::MB_ICONINFORMATION,
            );
        }
        _ => {
            if let Some(mask) = clean_mask_from_command(id) {
                start_cleanup(hwnd, CleanupSource::Manual, mask);
            } else if (ids::IDX_TRAY_POPUP_1..ids::IDX_TRAY_POPUP_1 + 13).contains(&id) {
                let values = util::generate_array(config::limit_value(), 99, 13);
                if let Some(&v) = values
                    .get((id - ids::IDX_TRAY_POPUP_1) as usize)
                    .filter(|v| **v != 0)
                {
                    config::set_bool("AutoreductEnable", true);
                    config::set_ulong("AutoreductValue", v);
                }
            } else if (ids::IDX_TRAY_POPUP_2..ids::IDX_TRAY_POPUP_2 + 13).contains(&id) {
                let values = util::generate_array(config::interval_value(), 1440, 13);
                if let Some(&v) = values
                    .get((id - ids::IDX_TRAY_POPUP_2) as usize)
                    .filter(|v| **v != 0)
                {
                    config::set_bool("AutoreductIntervalEnable", true);
                    config::set_ulong("AutoreductIntervalValue", v);
                }
            } else if id >= ids::IDX_LANGUAGE {
                choose_language((id - ids::IDX_LANGUAGE) as usize);
            }
        }
    }
    let _ = menu;
}

pub unsafe extern "system" fn main_proc(
    hwnd: HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let dpi = STATE.with(|c| c.borrow().as_ref().map(|s| s.dpi).unwrap_or(96));
    match msg {
        win32::WM_CREATE => {
            let icc = win32::INITCOMMONCONTROLSEX {
                dw_size: std::mem::size_of::<win32::INITCOMMONCONTROLSEX>() as u32,
                dw_icc: win32::ICC_LISTVIEW_CLASSES
                    | win32::ICC_UPDOWN_CLASS
                    | win32::ICC_HOTKEY_CLASS,
            };
            win32::InitCommonControlsEx(&icc);
            let dpi = win32::GetDpiForWindow(hwnd);
            STATE.with(|cell| {
                let mut state = cell.borrow_mut();
                let state = state.get_or_insert_with(AppState::default);
                state.hwnd = hwnd;
                state.dpi = dpi;
                state.fonts = [
                    style::font(dpi, 9, false),
                    style::font(dpi, 9, true),
                    style::font(dpi, 12, true),
                    style::font(dpi, 8, false),
                ];
                tray::init(&mut state.tray, dpi);
            });
            apply_caption(hwnd);
            if is_elevated() {
                set_privileges();
            }
            win32::SetTimer(hwnd, ids::UID as usize, ids::TIMER, std::ptr::null_mut());
            win32::SetTimer(hwnd, crate::updates::TIMER, 3600000, std::ptr::null_mut());
            crate::updates::check(hwnd, false);
            hotkey_init(hwnd);
            timer_callback(hwnd);
            if config::get_bool("AlwaysOnTop", false) {
                win32::SetWindowPos(
                    hwnd,
                    win32::HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    win32::SWP_NOMOVE | win32::SWP_NOSIZE,
                );
            }

            0
        }
        win32::WM_CLOSE => {
            win32::ShowWindow(hwnd, win32::SW_HIDE);
            0
        }
        win32::WM_DESTROY => {
            win32::KillTimer(hwnd, ids::UID as usize);
            win32::KillTimer(hwnd, crate::updates::TIMER);
            win32::UnregisterHotKey(hwnd, ids::UID as i32);
            cleanup::shutdown();
            STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    tray::remove(hwnd, &mut state.tray);
                    state.tray.destroy();
                    state.destroy_gdi();
                }
            });
            win32::PostQuitMessage(0);
            0
        }
        win32::WM_ERASEBKGND => {
            let rect = style::client_rect(hwnd);
            let p = STATE.with(|c| c.borrow().as_ref().map(|s| s.palette()).unwrap_or(DARK));
            style::fill(wparam as HDC, &rect, p.bg);
            1
        }
        win32::WM_PAINT => {
            let mut paint = win32::PAINTSTRUCT::default();
            let hdc = win32::BeginPaint(hwnd, &mut paint);
            if !hdc.is_null() {
                STATE.with(|cell| {
                    if let Some(state) = cell.borrow_mut().as_mut() {
                        let client = style::client_rect(hwnd);
                        state.ensure_buffer(client.right - client.left, client.bottom - client.top);
                        if !state.mem_dc.is_null() && !state.mem_bitmap.is_null() {
                            let old = win32::SelectObject(state.mem_dc, state.mem_bitmap);
                            paint_main(hwnd, state.mem_dc, state);
                            win32::BitBlt(
                                hdc,
                                0,
                                0,
                                client.right - client.left,
                                client.bottom - client.top,
                                state.mem_dc,
                                0,
                                0,
                                win32::SRCCOPY,
                            );
                            win32::SelectObject(state.mem_dc, old);
                        }
                    }
                });
                win32::EndPaint(hwnd, &paint);
            }
            0
        }
        win32::WM_SIZE | win32::WM_SHOWWINDOW => {
            win32::InvalidateRect(hwnd, std::ptr::null(), win32::FALSE);
            0
        }
        0x02a3 => {
            STATE.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    s.hover = None;
                    s.pressed = None;
                }
            });
            win32::InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        win32::WM_MOUSEMOVE => {
            win32::TrackMouseEvent(&mut win32::MouseTracking {
                size: std::mem::size_of::<win32::MouseTracking>() as u32,
                flags: 2,
                hwnd,
                time: 0,
            });
            let x = (lparam & 0xFFFF) as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i32;
            let l = main_layout(&style::client_rect(hwnd), dpi);
            let zone = main_hit(&l, dpi, x, y);
            STATE.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    if s.hover != zone {
                        s.hover = zone;
                        win32::InvalidateRect(hwnd, std::ptr::null(), win32::FALSE);
                    }
                }
            });
            0
        }
        win32::WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i32;
            let l = main_layout(&style::client_rect(hwnd), dpi);
            let zone = main_hit(&l, dpi, x, y);
            STATE.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    s.pressed = zone;
                }
            });
            win32::InvalidateRect(hwnd, std::ptr::null(), win32::FALSE);
            0
        }
        win32::WM_LBUTTONUP => {
            let x = (lparam & 0xFFFF) as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i32;
            let l = main_layout(&style::client_rect(hwnd), dpi);
            let pressed = STATE.with(|c| c.borrow_mut().as_mut().and_then(|s| s.pressed.take()));
            if pressed.is_none() || pressed != main_hit(&l, dpi, x, y) {
                win32::InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            if pressed == Some(Zone::Menu) {
                show_main_menu(hwnd, dpi);
            } else if style::hit(&settings_button(&l, dpi), x, y) {
                open_settings(hwnd);
            } else if style::hit(&l.arrow, x, y) {
                let menu = build_clean_dropdown();
                let mut pt = win32::POINT {
                    x: l.button.left,
                    y: l.button.bottom,
                };
                win32::ClientToScreen(hwnd, &mut pt);
                win32::TrackPopupMenu(
                    menu,
                    win32::TPM_LEFTALIGN,
                    pt.x,
                    pt.y,
                    0,
                    hwnd,
                    std::ptr::null(),
                );
                win32::DestroyMenu(menu);
            } else if style::hit(&l.button, x, y) && !cleanup::is_busy() {
                start_cleanup(hwnd, CleanupSource::Manual, 0);
            }
            STATE.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    s.pressed = None;
                }
            });
            win32::InvalidateRect(hwnd, std::ptr::null(), win32::FALSE);
            0
        }
        win32::WM_KEYDOWN => {
            match wparam & 0xFF {
                0x1B => show_hide_window(hwnd), // Esc
                13 if !cleanup::is_busy() => {
                    let quick = win32::GetAsyncKeyState(win32::VK_CONTROL as i32) < 0;
                    start_cleanup(
                        hwnd,
                        CleanupSource::Manual,
                        if quick { ids::REDUCT_MASK_QUICK } else { 0 },
                    );
                }
                0x79 => show_main_menu(hwnd, dpi),
                0x71 => open_settings(hwnd),                       // F2
                0x70 => handle_main_command(hwnd, ids::IDM_ABOUT), // F1
                _ => return win32::DefWindowProcW(hwnd, msg, wparam, lparam),
            }
            0
        }
        0x104 if wparam == 0x73 => {
            win32::ShowWindow(hwnd, win32::SW_HIDE);
            0
        }
        crate::updates::MESSAGE => {
            update_result(hwnd);
            0
        }
        win32::WM_TIMER if wparam == crate::updates::TIMER => {
            crate::updates::check(hwnd, false);
            0
        }
        win32::WM_TIMER => {
            timer_callback(hwnd);
            0
        }
        win32::WM_HOTKEY => {
            if wparam == ids::UID as usize {
                start_cleanup(hwnd, CleanupSource::Hotkey, 0);
            }
            0
        }
        win32::WM_COMMAND => {
            handle_main_command(hwnd, (wparam & 0xFFFF) as i32);
            0
        }
        win32::RM_CLEANUP_PROGRESS => {
            let done = wparam as u32;
            let total = ((lparam as u64) >> 16) as u32;
            let mask = (lparam as u32) & ids::REDUCT_MASK_ALL;
            STATE.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    s.progress = Some(Progress {
                        done,
                        total: total.max(1),
                        mask,
                    });
                }
            });
            win32::InvalidateRect(hwnd, std::ptr::null(), win32::FALSE);
            0
        }
        win32::RM_CLEANUP_RESULT => {
            let Some(job) = cleanup::result(hwnd) else {
                return 0;
            };
            STATE.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    s.progress = None;
                    s.last_observed = cleanup::last_observed();
                    s.last_duration = cleanup::last_duration();
                    s.summary = Some((job.succeeded, job.failed, job.skipped));
                }
            });
            timer_callback(hwnd);
            win32::InvalidateRect(hwnd, std::ptr::null(), win32::FALSE);
            0
        }
        win32::RM_TRAYICON => {
            match (lparam & 0xFFFF) as u16 {
                win32::NIN_KEYSELECT => {
                    if win32::GetForegroundWindow() != hwnd {
                        show_hide_window(hwnd);
                    }
                }
                ev if ev == win32::WM_LBUTTONDOWN as u16 || ev == win32::WM_MBUTTONDOWN as u16 => {
                    let action = if ev == win32::WM_MBUTTONDOWN as u16 {
                        config::get_long("TrayActionMc", 1) as i32
                    } else {
                        config::get_long("TrayActionDc", 0) as i32
                    };
                    match action {
                        1 => start_cleanup(hwnd, CleanupSource::Manual, 0),
                        2 => web_open("taskmgr.exe"),
                        _ => show_hide_window(hwnd),
                    }
                    win32::SetForegroundWindow(hwnd);
                }
                ev if ev == win32::WM_CONTEXTMENU as u16 || ev == win32::WM_RBUTTONUP as u16 => {
                    let mut pt = win32::POINT { x: 0, y: 0 };
                    win32::GetCursorPos(&mut pt);
                    show_tray_menu(hwnd, pt.x, pt.y);
                }
                _ => {}
            }
            0
        }
        win32::WM_DPICHANGED => {
            let new_dpi = (wparam & 0xFFFF) as u32;
            if lparam != 0 {
                let r = *(lparam as *const RECT);
                win32::SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    4,
                );
            }
            STATE.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    for f in s.fonts {
                        if !f.is_null() {
                            win32::DeleteObject(f);
                        }
                    }
                    s.fonts = [
                        style::font(new_dpi, 9, false),
                        style::font(new_dpi, 9, true),
                        style::font(new_dpi, 12, true),
                        style::font(new_dpi, 8, false),
                    ];
                    s.dpi = new_dpi;
                    s.controls.clear();
                    s.mem_size = (0, 0);
                    tray::init(&mut s.tray, new_dpi);
                    let percent = s.tray.ms_prev;
                    tray::create_icon(&mut s.tray, percent);
                }
            });
            win32::InvalidateRect(hwnd, std::ptr::null(), win32::FALSE);
            0
        }
        _ => win32::DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn center(width: i32, height: i32) -> (i32, i32) {
    unsafe {
        (
            ((win32::GetSystemMetrics(0) - width) / 2).max(0),
            ((win32::GetSystemMetrics(1) - height) / 2).max(0),
        )
    }
}
pub fn run() -> i32 {
    unsafe {
        let class_name = win32::wide("MemReductMain");
        let class = win32::WNDCLASSEXW {
            cb_size: std::mem::size_of::<win32::WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(main_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: std::ptr::null_mut(),
            h_icon: app_icon(),
            h_cursor: win32::LoadCursorW(std::ptr::null_mut(), win32::IDC_ARROW),
            hbr_background: win32::GetStockObject(win32::COLOR_WINDOW),
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: app_icon(),
        };
        win32::RegisterClassExW(&class);
        let dpi = win32::GetDpiForSystem();
        let title = win32::wide("Mem Reduct");
        let hwnd = win32::CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            win32::WS_POPUPWINDOW | win32::WS_MINIMIZEBOX | win32::WS_CAPTION | win32::WS_SYSMENU,
            center(style::scale(448, dpi), style::scale(516, dpi)).0,
            center(style::scale(448, dpi), style::scale(516, dpi)).1,
            style::scale(448, dpi),
            style::scale(516, dpi),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return 1;
        }
        if !config::get_bool("IsStartMinimized", false)
            && !std::env::args_os().any(|a| a.eq_ignore_ascii_case("-minimized"))
        {
            apply_caption(hwnd);
            win32::ShowWindow(hwnd, win32::SW_SHOWNORMAL);
            win32::UpdateWindow(hwnd);
        }
        if is_elevated() {
            if let Some(mask) = std::env::args_os().find_map(|a| {
                a.to_str()?
                    .strip_prefix("-clean-on-start=")?
                    .parse::<u32>()
                    .ok()
            }) {
                cleanup::start(hwnd, CleanupSource::Manual, mask);
            }
        }
        let mut msg = win32::MSG::default();
        while win32::GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            win32::TranslateMessage(&msg);
            win32::DispatchMessageW(&msg);
        }
        msg.wparam as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn main_layout_keeps_all_cards_clear_of_actions() {
        for dpi in [96, 120, 144, 192] {
            let scale = |v| style::scale(v, dpi);
            let r = RECT {
                left: 0,
                top: 0,
                right: scale(442),
                bottom: scale(456),
            };
            let l = main_layout(&r, dpi);
            assert!(l.cards[2].bottom < l.progress.top);
            assert!(settings_button(&l, dpi).bottom < l.button.top);
            for c in l.cards {
                assert!(c.bottom - c.top >= scale(80));
            }
        }
    }
    #[test]
    fn settings_rows_fit_and_do_not_overlap() {
        for dpi in [96, 120, 144, 192] {
            let scale = |v| style::scale(v, dpi);
            let r = RECT {
                left: 0,
                top: 0,
                right: scale(606),
                bottom: scale(504),
            };
            let (area, _, _, _, _) = settings_layout(&r, dpi);
            for page in 0..5 {
                let rows = build_controls(page, &area, dpi);
                for (i, c) in rows.iter().enumerate() {
                    let a = c.rect;
                    assert!(
                        a.bottom <= area.bottom && a.right <= area.right,
                        "page {page} id {}",
                        c.id
                    );
                    for b in rows.iter().skip(i + 1).map(|c| c.rect) {
                        assert!(
                            a.bottom <= b.top
                                || a.top >= b.bottom
                                || a.right <= b.left
                                || a.left >= b.right,
                            "page {page} id {}",
                            c.id
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn hover_paints_and_clears_on_leave() {
        unsafe {
            #[link(name = "gdi32")]
            extern "system" {
                fn GetPixel(dc: HDC, x: i32, y: i32) -> u32;
            }
            let class = win32::wide("STATIC");
            let hwnd = win32::CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                win32::WS_POPUP,
                0,
                0,
                448,
                480,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            assert!(!hwnd.is_null());
            let mut state = AppState {
                hwnd,
                dpi: 96,
                ..AppState::default()
            };
            state.ensure_buffer(448, 480);
            let dc = state.mem_dc;
            let old = win32::SelectObject(dc, state.mem_bitmap);
            STATE.with(|c| *c.borrow_mut() = Some(state));
            let sample = |event, x, y| {
                main_proc(hwnd, event, 0, (x | (y << 16)) as isize);
                STATE.with(|c| paint_main(hwnd, dc, c.borrow_mut().as_mut().unwrap()));
                GetPixel(dc, x, y)
            };
            for (x, y) in [(70, 445), (410, 453), (325, 395), (24, 30)] {
                let idle = sample(0x02a3, x, y);
                let hover = sample(win32::WM_MOUSEMOVE, x, y);
                assert_ne!(idle, hover, "hover at {x},{y}");
                assert_eq!(sample(0x02a3, x, y), idle);
            }
            win32::SelectObject(dc, old);
            STATE.with(|c| c.borrow_mut().take().unwrap().destroy_gdi());
            win32::DestroyWindow(hwnd);
        }
    }
    #[test]
    fn full_cleanup_retains_all_regions() {
        assert_eq!(cleanup::total_steps(ids::REDUCT_MASK_ALL), 8);
        assert_eq!(
            clean_mask_from_command(ids::IDM_CLEAN_QUICK),
            Some(ids::REDUCT_MASK_QUICK)
        );
        assert_eq!(cleanup::total_steps(ids::REDUCT_MASK_QUICK), 4);
        assert_eq!(ids::REDUCT_MASK_QUICK & ids::REDUCT_COMBINEMEMORYLISTS, 0);
        assert_eq!(
            ids::REDUCT_MASK_DEFAULT & (ids::REDUCT_MASK_FREEZES | ids::REDUCT_MODIFIEDFILECACHE),
            0
        );
    }
}
