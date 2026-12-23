//! Safe memory cleanup engine.
//!
//! All native cleanup operations run on a single background thread. The UI
//! thread never blocks, volume flushing uses documented Win32 APIs, and a
//! cancellation flag is checked between operations.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::config;
use crate::ids;
use crate::logging;
use crate::meminfo;
use crate::util::{self, CleanupSource};
use crate::win32::{self, HANDLE, HWND, NTSTATUS, WCHAR};

static COMPLETED: std::sync::Mutex<Option<CleanupJob>> = std::sync::Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);
static CANCELLED: AtomicBool = AtomicBool::new(false);
static LAST_ATTEMPT_TICK: AtomicU64 = AtomicU64::new(0);
static LAST_OBSERVED: AtomicU64 = AtomicU64::new(0);
static LAST_DURATION: AtomicU64 = AtomicU64::new(0);

const MAX_PATH: usize = 260;
const ORDER: [u32; 8] = [
    ids::REDUCT_WORKINGSET,
    ids::REDUCT_SYSTEMFILECACHE,
    ids::REDUCT_MODIFIEDFILECACHE,
    ids::REDUCT_MODIFIEDLIST,
    ids::REDUCT_STANDBYLIST,
    ids::REDUCT_STANDBYPRIORITY0LIST,
    ids::REDUCT_REGISTRYCACHE,
    ids::REDUCT_COMBINEMEMORYLISTS,
];

#[derive(Clone, Debug)]
pub struct CleanupJob {
    pub source: CleanupSource,
    pub mask: u32,
    pub succeeded: u32,
    pub failed: u32,
    pub skipped: u32,
    pub observed_bytes: u64,
    pub elapsed_ms: u64,
    pub memory_valid: bool,
}

impl CleanupJob {
    fn new(source: CleanupSource, mask: u32) -> Self {
        Self {
            source,
            mask,
            succeeded: 0,
            failed: 0,
            skipped: 0,
            observed_bytes: 0,
            elapsed_ms: 0,
            memory_valid: false,
        }
    }
}

pub fn is_busy() -> bool {
    BUSY.load(Ordering::Acquire)
}

pub fn last_observed() -> u64 {
    LAST_OBSERVED.load(Ordering::Acquire)
}

pub fn last_duration() -> u64 {
    LAST_DURATION.load(Ordering::Acquire)
}

fn tick() -> u64 {
    unsafe { win32::GetTickCount64() }
}

pub fn elapsed_seconds() -> u64 {
    let now = tick();
    let last = LAST_ATTEMPT_TICK.load(Ordering::Acquire);
    now.saturating_sub(last) / 1000
}

pub fn initialize(hwnd: HWND) {
    LAST_ATTEMPT_TICK.store(tick(), Ordering::Release);
    if !hwnd.is_null() {
        let _ = hwnd;
    }
}

pub fn shutdown() {
    CANCELLED.store(true, Ordering::Release);
}

fn is_cancelled() -> bool {
    CANCELLED.load(Ordering::Acquire)
}

fn os_version() -> (u32, u32) {
    let mut info = win32::RTL_OSVERSIONINFOW {
        dw_os_version_info_size: std::mem::size_of::<win32::RTL_OSVERSIONINFOW>() as u32,
        dw_major_version: 0,
        dw_minor_version: 0,
        dw_build_number: 0,
        dw_platform_id: 0,
        sz_c_sd_version: [0; 128],
    };
    let status = unsafe { win32::RtlGetVersion(&mut info) };
    if win32::nt_success(status) {
        (info.dw_major_version, info.dw_minor_version)
    } else {
        (6, 1)
    }
}

fn flush_fixed_volumes() -> NTSTATUS {
    let mut name = [0u16; MAX_PATH];
    let enumeration = unsafe { win32::FindFirstVolumeW(name.as_mut_ptr(), name.len() as u32) };
    if enumeration == win32::INVALID_HANDLE_VALUE {
        return win32::STATUS_UNSUCCESSFUL;
    }
    let mut status = win32::STATUS_SUCCESS;
    loop {
        if is_cancelled() {
            status = win32::STATUS_CANCELLED;
            break;
        }
        let len = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        if len == 0 {
            status = win32::STATUS_UNSUCCESSFUL;
            break;
        }
        let root = win32::from_wide(&name[..len]);
        if unsafe { win32::GetDriveTypeW(name.as_ptr()) } != win32::DRIVE_FIXED {
            if unsafe { win32::FindNextVolumeW(enumeration, name.as_mut_ptr(), name.len() as u32) }
                == 0
            {
                break;
            }
            continue;
        }
        let mut volume_name = root;
        if !volume_name.ends_with('\\') {
            status = win32::STATUS_UNSUCCESSFUL;
        } else {
            volume_name.pop();
            let wide = win32::wide(&volume_name);
            let volume = unsafe {
                win32::CreateFileW(
                    wide.as_ptr(),
                    win32::GENERIC_WRITE,
                    win32::FILE_SHARE_READ | win32::FILE_SHARE_WRITE,
                    std::ptr::null(),
                    win32::OPEN_EXISTING,
                    win32::FILE_ATTRIBUTE_NORMAL,
                    std::ptr::null_mut(),
                )
            };
            if volume == win32::INVALID_HANDLE_VALUE {
                let error = unsafe { win32::GetLastError() };
                logging::log_line("CreateFileW(volume)", &format!("{error} {volume_name}"));
                status = win32::STATUS_UNSUCCESSFUL;
            } else {
                if unsafe { win32::FlushFileBuffers(volume) } == win32::FALSE {
                    let error = unsafe { win32::GetLastError() };
                    logging::log_line("FlushFileBuffers", &format!("{error} {volume_name}"));
                    status = win32::STATUS_UNSUCCESSFUL;
                }
                unsafe { win32::CloseHandle(volume) };
            }
        }
        if unsafe { win32::FindNextVolumeW(enumeration, name.as_mut_ptr(), name.len() as u32) } == 0
        {
            break;
        }
    }
    let error = unsafe { win32::GetLastError() };
    unsafe { win32::FindVolumeClose(enumeration) };
    if error != win32::ERROR_NO_MORE_FILES && status != win32::STATUS_CANCELLED {
        status = win32::STATUS_UNSUCCESSFUL;
    }
    status
}

fn perform_step(mask: u32) -> NTSTATUS {
    if is_cancelled() {
        return win32::STATUS_CANCELLED;
    }
    match mask {
        ids::REDUCT_WORKINGSET
        | ids::REDUCT_MODIFIEDLIST
        | ids::REDUCT_STANDBYLIST
        | ids::REDUCT_STANDBYPRIORITY0LIST => {
            let command: u32 = match mask {
                ids::REDUCT_WORKINGSET => win32::MEMORY_EMPTY_WORKING_SETS,
                ids::REDUCT_MODIFIEDLIST => win32::MEMORY_FLUSH_MODIFIED_LIST,
                ids::REDUCT_STANDBYLIST => win32::MEMORY_PURGE_STANDBY_LIST,
                _ => win32::MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST,
            };
            unsafe {
                win32::NtSetSystemInformation(
                    win32::SYSTEM_MEMORY_LIST_INFORMATION_CLASS,
                    &command as *const _ as *mut std::ffi::c_void,
                    std::mem::size_of::<u32>() as u32,
                )
            }
        }
        ids::REDUCT_SYSTEMFILECACHE => {
            let mut cache = meminfo::SystemFileCacheInformation::trim_request();
            unsafe {
                win32::NtSetSystemInformation(
                    81,
                    std::ptr::from_mut(&mut cache).cast(),
                    std::mem::size_of_val(&cache) as u32,
                )
            }
        }
        ids::REDUCT_MODIFIEDFILECACHE => flush_fixed_volumes(),
        ids::REDUCT_REGISTRYCACHE => {
            let (major, minor) = os_version();
            if major < 6 || (major == 6 && minor < 3) {
                return win32::STATUS_NOT_SUPPORTED;
            }
            unsafe {
                win32::NtSetSystemInformation(
                    win32::SYSTEM_REGISTRY_RECONCILIATION_INFORMATION_CLASS,
                    std::ptr::null_mut(),
                    0,
                )
            }
        }
        ids::REDUCT_COMBINEMEMORYLISTS => {
            let (major, _) = os_version();
            if major < 10 {
                return win32::STATUS_NOT_SUPPORTED;
            }
            let mut combine = [0u8; 24];
            unsafe {
                win32::NtSetSystemInformation(
                    win32::SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION_CLASS,
                    combine.as_mut_ptr() as *mut std::ffi::c_void,
                    combine.len() as u32,
                )
            }
        }
        _ => win32::STATUS_INVALID_PARAMETER,
    }
}

pub fn total_steps(mask: u32) -> u32 {
    ORDER.iter().filter(|m| (mask & *m) == **m).count() as u32
}

fn run_job(job: &mut CleanupJob, hwnd: usize) {
    let started = Instant::now();
    let total = total_steps(job.mask).max(1);
    let before = meminfo::get_memory_info().physical_memory;
    let mut done = 0u32;
    let trace = config::get_bool("LogCleanResults", false);
    for mask in ORDER {
        if !((job.mask & mask) == mask) {
            continue;
        }
        if is_cancelled() {
            break;
        }
        post_progress(hwnd, done, total, mask);
        let t = Instant::now();
        let status = perform_step(mask);
        if trace {
            logging::log_line(
                "step",
                &format!(
                    "mask=0x{mask:02X} status=0x{status:08X} elapsed_us={}",
                    t.elapsed().as_micros()
                ),
            );
        }
        match status {
            status
                if status == win32::STATUS_NOT_SUPPORTED || status == win32::STATUS_CANCELLED =>
            {
                job.skipped += 1;
            }
            status if win32::nt_success(status) => {
                job.succeeded += 1;
            }
            status => {
                job.failed += 1;
                logging::log_line(
                    "NtSetSystemInformation",
                    &format!("mask=0x{mask:02X} status=0x{status:08X}"),
                );
            }
        }
        done += 1;
        post_progress(hwnd, done, total, mask);
    }
    let after = meminfo::get_memory_info().physical_memory;
    job.memory_valid = before.total_bytes > 0 && after.total_bytes > 0;
    if job.memory_valid {
        job.observed_bytes = after.free_bytes.saturating_sub(before.free_bytes);
    }
    job.elapsed_ms = started.elapsed().as_millis() as u64;
}

fn post_progress(hwnd: usize, done: u32, total: u32, mask: u32) {
    if hwnd == 0 {
        return;
    }
    let packed = ((total as isize) << 16) | (mask as isize);
    unsafe {
        win32::PostMessageW(
            hwnd as HWND,
            win32::RM_CLEANUP_PROGRESS,
            done as usize,
            packed,
        );
    }
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Mask actually used by the automatic timer.
///
/// The volume flush is always excluded: it was the source of the UI hang in
/// 3.5.2/3.5.3. Expensive standby/modified-list operations are opt-in.
pub fn automatic_mask(base: u32, allow_expensive: bool) -> u32 {
    let mut mask = base & ids::REDUCT_MASK_ALL;
    if !allow_expensive {
        mask &= !ids::REDUCT_MASK_FREEZES;
    }
    mask & !ids::REDUCT_MODIFIEDFILECACHE
}

pub fn start(hwnd: HWND, source: CleanupSource, requested_mask: u32) -> bool {
    let mut mask = requested_mask & ids::REDUCT_MASK_ALL;
    if mask == 0 {
        mask = config::mask();
    }
    if source == CleanupSource::Auto {
        mask = automatic_mask(mask, config::get_bool("IsAllowStandbyListCleanup", false));
    }
    if mask == 0
        || BUSY
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
    {
        return false;
    }
    CANCELLED.store(false, Ordering::Release);
    LAST_ATTEMPT_TICK.store(tick(), Ordering::Release);
    config::set_long64("StatisticLastAttempt", unix_seconds());

    let mut job = CleanupJob::new(source, mask);
    if hwnd.is_null() {
        run_job(&mut job, 0);
        finish(hwnd, job);
        return true;
    }

    let hwnd_bits = hwnd as usize;
    let spawned = std::thread::Builder::new()
        .name("MemoryCleanup".to_string())
        .spawn(move || {
            run_job(&mut job, hwnd_bits);
            *COMPLETED.lock().unwrap_or_else(|e| e.into_inner()) = Some(job);
            if unsafe { win32::PostMessageW(hwnd_bits as HWND, win32::RM_CLEANUP_RESULT, 0, 0) }
                == 0
            {
                COMPLETED.lock().unwrap_or_else(|e| e.into_inner()).take();
                BUSY.store(false, Ordering::Release);
            }
        });
    if spawned.is_err() {
        BUSY.store(false, Ordering::Release);
        let text = win32::wide(crate::locale::messages()[1]);
        let caption = win32::wide("Mem Reduct");
        unsafe {
            win32::MessageBoxW(hwnd, text.as_ptr(), caption.as_ptr(), win32::MB_ICONSTOP);
        }
        return false;
    }
    true
}

/// Window messages are notifications only. Job data stays in process.
pub fn result(hwnd: HWND) -> Option<CleanupJob> {
    let job = COMPLETED.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    finish(hwnd, job.clone());
    Some(job)
}
fn finish(hwnd: HWND, job: CleanupJob) {
    LAST_ATTEMPT_TICK.store(tick(), Ordering::Release);
    LAST_OBSERVED.store(job.observed_bytes, Ordering::Release);
    LAST_DURATION.store(job.elapsed_ms, Ordering::Release);
    if job.succeeded > 0 {
        config::set_long64("StatisticLastReduct", unix_seconds());
    }

    let observed = if job.memory_valid {
        util::format_bytesize64(job.observed_bytes)
    } else {
        "—".to_string()
    };
    let title = if job.succeeded == 0 {
        crate::locale::messages()[1].to_owned()
    } else {
        let text = crate::locale::get_string(ids::IDS_STATUS_CLEANED);
        if text.contains("%s") {
            text.replace("%s", &observed)
        } else {
            format!("+{observed}")
        }
    };
    let message = if crate::locale::is_ru() {
        format!(
            "{title}\r\nУспешно: {} · Ошибок: {} · Пропущено: {} · {} мс",
            job.succeeded, job.failed, job.skipped, job.elapsed_ms
        )
    } else {
        format!(
            "{title}\r\n✓ {}   × {}   — {}   ·   {} ms",
            job.succeeded, job.failed, job.skipped, job.elapsed_ms
        )
    };

    if hwnd.is_null() {
        let text = win32::wide(&message);
        let caption = win32::wide("Mem Reduct");
        let flags = if job.failed > 0 {
            win32::MB_ICONWARNING
        } else {
            win32::MB_ICONINFORMATION
        };
        unsafe { win32::MessageBoxW(hwnd, text.as_ptr(), caption.as_ptr(), flags) };
    } else {
        if config::get_bool("BalloonCleanResults", true) {
            let mut flags = if job.failed > 0 {
                win32::NIIF_WARNING
            } else {
                win32::NIIF_INFO
            };
            if !config::get_bool("IsNotificationsSound", true) {
                flags |= win32::NIIF_NOSOUND;
            }
            crate::tray::popup(hwnd, flags, "Mem Reduct", &message);
        }
    }

    if config::get_bool("LogCleanResults", false) {
        logging::log_line(
            util::cleanup_reason(job.source),
            &format!(
                "succeeded={} failed={} skipped={} observed={} duration_ms={}",
                job.succeeded, job.failed, job.skipped, job.observed_bytes, job.elapsed_ms
            ),
        );
    }
    BUSY.store(false, Ordering::Release);
}

/// Keep the import used on every target even if a feature is compiled out.
#[allow(dead_code)]
fn _assert_types(_: HANDLE, _: WCHAR, _: &Duration) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_mask_never_flushes_volumes() {
        let mask = automatic_mask(ids::REDUCT_MASK_ALL, true);
        assert_eq!(mask & ids::REDUCT_MODIFIEDFILECACHE, 0);
    }

    #[test]
    fn automatic_mask_strips_expensive_regions_unless_allowed() {
        let base = ids::REDUCT_MASK_ALL;
        let strict = automatic_mask(base, false);
        assert_eq!(strict & ids::REDUCT_MASK_FREEZES, 0);
        let allowed = automatic_mask(base, true);
        assert_eq!(allowed & ids::REDUCT_MASK_FREEZES, ids::REDUCT_MASK_FREEZES);
    }
}
