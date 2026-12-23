//! Configuration storage: INI file in portable mode or under AppData.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::OnceLock;

use crate::ids;
use crate::win32::{self, WCHAR};

const SECTION: &str = "memreduct";
const APP_AUTHOR: &str = "Henry++";
const APP_NAME: &str = "Mem Reduct";
const APP_SHORT: &str = "memreduct";

static PATH: OnceLock<PathBuf> = OnceLock::new();

fn exe_path() -> PathBuf {
    let mut buffer = vec![0u16; 32768];
    let len = unsafe {
        win32::GetModuleFileNameW(
            std::ptr::null_mut(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
        )
    };
    let len = len as usize;
    let os = OsString::from_wide(&buffer[..len.min(buffer.len())]);
    PathBuf::from(os)
}

fn exe_dir() -> PathBuf {
    exe_path()
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .to_path_buf()
}

fn is_portable() -> bool {
    let cmdline = crate::util::command_line_args();
    if cmdline
        .iter()
        .any(|arg| arg.eq_ignore_ascii_case("-portable"))
    {
        return true;
    }
    let dir = exe_dir();
    dir.join("portable.dat").exists() || dir.join("memreduct.ini").exists()
}

pub fn config_path() -> &'static PathBuf {
    PATH.get_or_init(|| {
        if is_portable() {
            exe_dir().join("memreduct.ini")
        } else {
            let mut wide = win32::wide("\\Henry++\\Mem Reduct\\memreduct.ini");
            // SHGetFolderPath for APPDATA (CSIDL_APPDATA = 26).
            let mut path = vec![0u16; 32768];
            let hr = unsafe {
                win32::SHGetFolderPathW(
                    std::ptr::null_mut(),
                    26,
                    std::ptr::null_mut(),
                    0,
                    path.as_mut_ptr(),
                )
            };
            if hr >= 0 {
                let base = win32::from_wide(&path);
                PathBuf::from(base)
                    .join("Henry++")
                    .join("Mem Reduct")
                    .join("memreduct.ini")
            } else {
                let _ = wide.as_mut_ptr();
                exe_dir().join("memreduct.ini")
            }
        }
    })
}

fn wide_key(key: &str) -> Vec<WCHAR> {
    win32::wide(key)
}

fn wide_section() -> &'static [WCHAR] {
    static NAME: OnceLock<Vec<WCHAR>> = OnceLock::new();
    NAME.get_or_init(|| win32::wide(SECTION))
}
fn ini_path() -> &'static [WCHAR] {
    static WIDE: OnceLock<Vec<WCHAR>> = OnceLock::new();
    WIDE.get_or_init(|| crate::util::wide_path(config_path()))
}

fn wide_default(value: &str) -> Vec<WCHAR> {
    win32::wide(value)
}

pub fn get_string(key: &str, default: &str) -> String {
    let section = wide_section();
    let k = wide_key(key);
    let d = wide_default(default);
    let mut buffer = [0u16; 512];
    let path = ini_path();
    let len = unsafe {
        win32::GetPrivateProfileStringW(
            section.as_ptr(),
            k.as_ptr(),
            d.as_ptr(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            path.as_ptr(),
        )
    };
    if len as usize == buffer.len() - 1 {
        let mut long = vec![0u16; 4096];
        let n = unsafe {
            win32::GetPrivateProfileStringW(
                section.as_ptr(),
                k.as_ptr(),
                d.as_ptr(),
                long.as_mut_ptr(),
                long.len() as u32,
                path.as_ptr(),
            )
        };
        return win32::from_wide(&long[..n as usize]);
    }
    win32::from_wide(&buffer[..len as usize])
}

pub fn set_string(key: &str, value: &str) {
    MONITOR.with(|c| c.set(None));
    if let Some(dir) = config_path().parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let section = wide_section();
    let k = wide_key(key);
    let v = win32::wide(value);
    let path = ini_path();
    unsafe {
        win32::WritePrivateProfileStringW(section.as_ptr(), k.as_ptr(), v.as_ptr(), path.as_ptr());
    }
}

pub fn delete_key(key: &str) {
    MONITOR.with(|c| c.set(None));
    let section = wide_section();
    let k = wide_key(key);
    let path = ini_path();
    unsafe {
        win32::WritePrivateProfileStringW(
            section.as_ptr(),
            k.as_ptr(),
            std::ptr::null(),
            path.as_ptr(),
        );
    }
}

pub fn get_bool(key: &str, default: bool) -> bool {
    matches!(
        get_string(key, if default { "1" } else { "0" }).trim(),
        "1" | "true" | "True" | "TRUE"
    )
}

pub fn set_bool(key: &str, value: bool) {
    set_string(key, if value { "1" } else { "0" });
}

pub fn invert_bool(key: &str, default: bool) -> bool {
    let value = !get_bool(key, default);
    set_bool(key, value);
    value
}

pub fn get_long(key: &str, default: i64) -> i64 {
    get_string(key, &default.to_string())
        .trim()
        .parse()
        .unwrap_or(default)
}

pub fn set_long(key: &str, value: i64) {
    set_string(key, &value.to_string());
}

pub fn get_ulong(key: &str, default: u32) -> u32 {
    get_long(key, default as i64).max(0) as u32
}

pub fn set_ulong(key: &str, value: u32) {
    set_long(key, value as i64);
}

pub fn set_long64(key: &str, value: u64) {
    set_string(key, &value.to_string());
}

pub fn clamp(value: u32, min: u32, max: u32) -> u32 {
    value.clamp(min, max)
}

pub fn limit_value() -> u32 {
    clamp(
        get_ulong("AutoreductValue", ids::DEFAULT_AUTOREDUCT_VAL),
        0,
        100,
    )
}

pub fn interval_value() -> u32 {
    clamp(
        get_ulong(
            "AutoreductIntervalValue",
            ids::DEFAULT_AUTOREDUCTINTERVAL_VAL,
        ),
        1,
        1440,
    )
}

pub fn danger_value() -> u32 {
    clamp(
        get_ulong("TrayLevelDanger", ids::DEFAULT_DANGER_LEVEL),
        0,
        100,
    )
}

pub fn warning_value() -> u32 {
    clamp(
        get_ulong("TrayLevelWarning", ids::DEFAULT_WARNING_LEVEL),
        0,
        100,
    )
}

pub fn mask() -> u32 {
    get_ulong("ReductMask2", ids::REDUCT_MASK_DEFAULT) & ids::REDUCT_MASK_ALL
}

pub fn log_path() -> PathBuf {
    let dir = if is_portable() {
        exe_dir()
    } else {
        let mut path = vec![0u16; 32768];
        let hr = unsafe {
            win32::SHGetFolderPathW(
                std::ptr::null_mut(),
                26,
                std::ptr::null_mut(),
                0,
                path.as_mut_ptr(),
            )
        };
        if hr >= 0 {
            PathBuf::from(win32::from_wide(&path))
                .join(APP_AUTHOR)
                .join(APP_NAME)
        } else {
            exe_dir()
        }
    };
    dir.join(format!("{APP_SHORT}_debug.log"))
}

// Keep INI reads out of painting and sampling. Reload after local edits and
// periodically for external changes. These fields are read by the UI thread.
#[derive(Clone, Copy)]
pub struct MonitorOptions {
    pub warn: u32,
    pub danger: u32,
    pub limit: Option<u32>,
    pub interval: Option<u64>,
}
thread_local! {static MONITOR:std::cell::Cell<Option<(u64,MonitorOptions)>>=const{std::cell::Cell::new(None)};}
pub fn monitor() -> MonitorOptions {
    MONITOR.with(|cache| {
        let now = unsafe { win32::GetTickCount64() };
        if let Some((at, value)) = cache.get() {
            if now.saturating_sub(at) < 10000 {
                return value;
            }
        }
        let value = MonitorOptions {
            warn: warning_value(),
            danger: danger_value(),
            limit: get_bool("AutoreductEnable", false).then(limit_value),
            interval: get_bool("AutoreductIntervalEnable", false)
                .then(|| u64::from(interval_value()) * 60),
        };
        cache.set(Some((now, value)));
        value
    })
}
