//! Memory information, mirroring routine's `_r_sys_getmemoryinfo`.

use crate::win32::{self, NTSTATUS};

#[derive(Clone, Copy, Default, Debug)]
pub struct MemoryUsage {
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
    pub percent: u32,
    pub percent_f: f64,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct MemoryInfo {
    pub physical_memory: MemoryUsage,
    pub page_file: MemoryUsage,
    pub system_cache: MemoryUsage,
}

#[repr(C)]
#[derive(Default)]
struct SystemBasicInformation {
    reserved: u32,
    timer_resolution: u32,
    page_size: u32,
    number_of_physical_pages: u32,
    lowest_physical_page_number: u32,
    highest_physical_page_number: u32,
    allocation_granularity: u32,
    minimum_user_mode_address: usize,
    maximum_user_mode_address: usize,
    active_processors_affinity_mask: usize,
    number_of_processors: u8,
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct SystemFileCacheInformation {
    current_size: usize,
    peak_size: usize,
    page_fault_count: u32,
    minimum_working_set: usize,
    maximum_working_set: usize,
    current_size_including_transition_in_pages: usize,
    peak_size_including_transition_in_pages: usize,
    transition_re_purpose_count: u32,
    flags: u32,
}

#[repr(C)]
#[derive(Default)]
struct SystemPageFileInformation {
    next_entry_offset: u32,
    total_size: u32,
    total_in_use: u32,
    peak_usage: u32,
    page_file_name: [u8; 16],
}

impl SystemFileCacheInformation {
    pub fn trim_request() -> Self {
        Self {
            minimum_working_set: usize::MAX,
            maximum_working_set: usize::MAX,
            ..Self::default()
        }
    }
}
#[test]
fn cache_request_uses_working_set_fields() {
    let r = SystemFileCacheInformation::trim_request();
    assert_eq!((r.current_size, r.peak_size), (0, 0));
    assert_eq!(
        (r.minimum_working_set, r.maximum_working_set),
        (usize::MAX, usize::MAX)
    );
    assert_eq!(
        std::mem::size_of_val(&r),
        if usize::BITS == 64 { 64 } else { 36 }
    );
}
fn fill_usage(usage: &mut MemoryUsage) {
    usage.used_bytes = usage.total_bytes.saturating_sub(usage.free_bytes);
    usage.percent_f = crate::util::percent_of(usage.used_bytes, usage.total_bytes);
    usage.percent = usage.percent_f as u32;
}

pub fn get_memory_info() -> MemoryInfo {
    let mut info = MemoryInfo::default();
    let mut basic = SystemBasicInformation::default();
    let status = unsafe {
        win32::NtQuerySystemInformation(
            win32::SYSTEM_BASIC_INFORMATION_CLASS,
            &mut basic as *mut _ as *mut std::ffi::c_void,
            std::mem::size_of::<SystemBasicInformation>() as u32,
            std::ptr::null_mut(),
        )
    };
    if !win32::nt_success(status) {
        return info;
    }
    let page_size = basic.page_size as u64;
    info.physical_memory.total_bytes =
        (basic.number_of_physical_pages as u64).saturating_mul(page_size);

    // SYSTEM_PERFORMANCE_INFORMATION is large; only AvailablePages at offset 44 is used.
    let mut perf = [0u8; 1024];
    let status = unsafe {
        win32::NtQuerySystemInformation(
            win32::SYSTEM_PERFORMANCE_INFORMATION_CLASS,
            perf.as_mut_ptr() as *mut std::ffi::c_void,
            perf.len() as u32,
            std::ptr::null_mut(),
        )
    };
    if win32::nt_success(status) {
        let available = u32::from_ne_bytes([perf[44], perf[45], perf[46], perf[47]]) as u64;
        info.physical_memory.free_bytes = available.saturating_mul(page_size);
        fill_usage(&mut info.physical_memory);
    }

    let mut cache = SystemFileCacheInformation::default();
    let status = unsafe {
        win32::NtQuerySystemInformation(
            win32::SYSTEM_FILECACHE_INFORMATION_CLASS,
            &mut cache as *mut _ as *mut std::ffi::c_void,
            std::mem::size_of::<SystemFileCacheInformation>() as u32,
            std::ptr::null_mut(),
        )
    };
    if win32::nt_success(status) {
        info.system_cache.total_bytes = cache.peak_size as u64;
        info.system_cache.used_bytes = cache.current_size as u64;
        info.system_cache.free_bytes =
            (cache.peak_size as u64).saturating_sub(cache.current_size as u64);
        info.system_cache.percent_f =
            crate::util::percent_of(info.system_cache.used_bytes, info.system_cache.total_bytes);
        info.system_cache.percent = info.system_cache.percent_f as u32;
    }

    let mut length: u32 = 512;
    let mut buffer = vec![0u8; length as usize];
    loop {
        let status: NTSTATUS = unsafe {
            win32::NtQuerySystemInformation(
                win32::SYSTEM_PAGEFILE_INFORMATION_CLASS,
                buffer.as_mut_ptr() as *mut std::ffi::c_void,
                length,
                std::ptr::null_mut(),
            )
        };
        if status != win32::STATUS_INFO_LENGTH_MISMATCH || length >= 1 << 20 {
            if win32::nt_success(status) {
                let mut offset = 0usize;
                while offset + std::mem::size_of::<SystemPageFileInformation>() <= buffer.len() {
                    let entry = unsafe {
                        buffer
                            .as_ptr()
                            .add(offset)
                            .cast::<SystemPageFileInformation>()
                            .read_unaligned()
                    };
                    if entry.total_size == 0 {
                        break;
                    }
                    info.page_file.total_bytes = info
                        .page_file
                        .total_bytes
                        .saturating_add((entry.total_size as u64).saturating_mul(page_size));
                    info.page_file.used_bytes = info
                        .page_file
                        .used_bytes
                        .saturating_add((entry.total_in_use as u64).saturating_mul(page_size));
                    info.page_file.free_bytes = info.page_file.free_bytes.saturating_add(
                        (entry.total_size as u64)
                            .saturating_sub(entry.total_in_use as u64)
                            .saturating_mul(page_size),
                    );
                    if entry.next_entry_offset == 0 {
                        break;
                    }
                    offset = offset.saturating_add(entry.next_entry_offset as usize);
                }
                fill_usage(&mut info.page_file);
            }
            break;
        }
        length *= 2;
        buffer.resize(length as usize, 0);
    }

    info
}
