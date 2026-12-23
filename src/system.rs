use crate::util;
use crate::win32::{self, HANDLE};

fn reg_open(path: &str, access: u32) -> Option<HANDLE> {
    let mut key = std::ptr::null_mut();
    let path = win32::wide(path);
    let status = unsafe {
        win32::RegOpenKeyExW(win32::HKEY_CURRENT_USER, path.as_ptr(), 0, access, &mut key)
    };
    if status == 0 {
        Some(key)
    } else {
        None
    }
}

fn reg_string(key: HANDLE, name: &str) -> Option<String> {
    let name = win32::wide(name);
    let mut len = 0u32;
    let status = unsafe {
        win32::RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut len,
        )
    };
    if status != 0 || len == 0 {
        return None;
    }
    let mut buffer = vec![0u16; len as usize / 2 + 1];
    let status = unsafe {
        win32::RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            buffer.as_mut_ptr() as *mut u8,
            &mut len,
        )
    };
    if status != 0 {
        return None;
    }
    Some(win32::from_wide(&buffer))
}

pub fn autorun_enabled() -> bool {
    let Some(key) = reg_open(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
        win32::KEY_READ,
    ) else {
        return false;
    };
    let value = reg_string(key, "Mem Reduct Rust").unwrap_or_default();
    unsafe { win32::RegCloseKey(key) };
    let mut path = util::exe_path_wide();
    if path.last() == Some(&0) {
        path.pop();
    }
    let expected = win32::from_wide(&path);
    value.to_lowercase().contains(&expected.to_lowercase())
}

pub fn toggle_autorun() {
    let Some(key) = reg_open(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
        win32::KEY_WRITE,
    ) else {
        return;
    };
    let name = win32::wide("Mem Reduct Rust");
    if autorun_enabled() {
        unsafe { win32::RegDeleteValueW(key, name.as_ptr()) };
    } else {
        let mut path = util::exe_path_wide();
        if path.last() == Some(&0) {
            path.pop();
        }
        let exe = win32::from_wide(&path);
        let value = win32::wide(&format!("\"{exe}\" -minimized"));
        unsafe {
            win32::RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                win32::REG_SZ,
                value.as_ptr() as *const u8,
                (value.len() * 2) as u32,
            );
        }
    }
    unsafe { win32::RegCloseKey(key) };
}
