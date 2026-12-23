//! Small helpers shared by the port.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use crate::win32::{self, WCHAR};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupSource {
    Auto,
    Manual,
    Hotkey,
    CommandLine,
}

pub fn wide_path(path: &Path) -> Vec<WCHAR> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn exe_path_wide() -> Vec<WCHAR> {
    let mut buffer = vec![0u16; 32768];
    let len = unsafe {
        win32::GetModuleFileNameW(
            std::ptr::null_mut(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
        )
    } as usize;
    buffer.truncate(len);
    buffer.push(0);
    buffer
}

pub fn exe_dir_wide() -> Vec<WCHAR> {
    let path = exe_path_wide();
    let mut end = path.len().saturating_sub(1);
    while end > 0 && path[end - 1] != b'\\' as u16 && path[end - 1] != b'/' as u16 {
        end -= 1;
    }
    let mut result = path[..end].to_vec();
    result.push(0);
    result
}

pub fn command_line_args() -> Vec<String> {
    command_line_args_wide()
        .iter()
        .map(|arg| win32::from_wide(arg))
        .collect()
}

pub fn command_line_args_wide() -> Vec<Vec<WCHAR>> {
    let raw = unsafe { win32::GetCommandLineW() };
    if raw.is_null() {
        return Vec::new();
    }
    let mut count: i32 = 0;
    let args = unsafe { win32::CommandLineToArgvW(raw, &mut count) };
    if args.is_null() || count <= 0 {
        return Vec::new();
    }
    let slice = unsafe { std::slice::from_raw_parts(args, count as usize) };
    slice
        .iter()
        .map(|p| {
            let mut len = 0;
            unsafe {
                while *p.add(len) != 0 {
                    len += 1;
                }
                std::slice::from_raw_parts(*p, len).to_vec()
            }
        })
        .collect()
}

pub fn format_bytesize64(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB", "PB"];
    let mut value = bytes as f64 / 1024.0;
    let mut index = 0usize;
    while value >= 1024.0 && index + 1 < units.len() {
        value /= 1024.0;
        index += 1;
    }
    if value < 10.0 {
        format!("{value:.1} {}", units[index])
    } else {
        format!("{value:.0} {}", units[index])
    }
}

pub fn percent_of(used: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        used as f64 * 100.0 / total as f64
    }
}

/// Port of `_app_generate_array`: presets plus values around the current one.
pub fn generate_array(value: u32, max_value: u32, count: usize) -> Vec<u32> {
    let mut values: Vec<u32> = (1..9).map(|i| i * 10).collect();
    let start = value.saturating_sub(2).max(1);
    let end = value.saturating_add(2);
    for index in start..=end {
        if index >= 5 {
            values.push(index);
        }
    }
    values.sort_unstable();
    values.dedup();
    values.retain(|v| *v <= max_value);
    values.truncate(count);
    let mut result = vec![0u32; count];
    result[..values.len()].copy_from_slice(&values);
    result
}

pub fn cleanup_reason(source: CleanupSource) -> &'static str {
    match source {
        CleanupSource::Auto => "Cleanup (Auto)",
        CleanupSource::Manual => "Cleanup (Manual)",
        CleanupSource::Hotkey => "Cleanup (Hotkey)",
        CleanupSource::CommandLine => "Cleanup (Command-line)",
    }
}

pub fn make_word(low: u8, high: u8) -> u16 {
    u16::from_le_bytes([low, high])
}

pub fn hi_byte(value: u16) -> u8 {
    (value >> 8) as u8
}

pub fn lo_byte(value: u16) -> u8 {
    value as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_array_matches_original_presets() {
        let values = generate_array(90, 100, 13);
        assert_eq!(values[0], 10);
        assert_eq!(values[7], 80);
        assert!(values.contains(&88));
        assert!(values.contains(&89));
        assert!(values.contains(&90));
        assert!(values.contains(&91));
        assert!(values.contains(&92));
        assert_eq!(values.windows(2).filter(|w| w[0] > w[1]).count(), 0);
    }

    #[test]
    fn generate_array_respects_maximum_and_count() {
        let values = generate_array(30, 30, 13);
        assert!(values.iter().all(|v| *v == 0 || *v <= 30));
        assert!(values.contains(&30));
    }

    #[test]
    fn percent_of_handles_zero_total() {
        assert_eq!(percent_of(0, 0), 0.0);
        assert_eq!(percent_of(1, 2), 50.0);
    }

    #[test]
    fn format_bytesize_is_human_readable() {
        assert_eq!(format_bytesize64(0), "0 B");
        assert_eq!(format_bytesize64(1023), "1023 B");
        assert!(format_bytesize64(1024).ends_with(" KB"));
        assert!(format_bytesize64(1024 * 1024).ends_with(" MB"));
    }

    #[test]
    fn cleanup_reason_strings_match_original() {
        assert_eq!(cleanup_reason(CleanupSource::Auto), "Cleanup (Auto)");
        assert_eq!(cleanup_reason(CleanupSource::Manual), "Cleanup (Manual)");
        assert_eq!(cleanup_reason(CleanupSource::Hotkey), "Cleanup (Hotkey)");
        assert_eq!(
            cleanup_reason(CleanupSource::CommandLine),
            "Cleanup (Command-line)"
        );
    }

    #[test]
    fn hotkey_word_round_trip() {
        let word = make_word(win32::VK_F1 as u8, 0);
        assert_eq!(lo_byte(word), win32::VK_F1 as u8);
        assert_eq!(hi_byte(word), 0);
    }
}
