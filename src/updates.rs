//! Only the Rust fork can provide updates. Never execute downloaded binaries.
use crate::{config, win32};
use std::os::windows::process::CommandExt;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MESSAGE: u32 = win32::WM_APP + 61;
pub const TIMER: usize = 8122;
static CHECKING: AtomicBool = AtomicBool::new(false);
static RESULT: Mutex<Option<(Outcome, bool)>> = Mutex::new(None);

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Current,
    New(String),
    Unavailable,
    Error,
}
fn valid_repo(repo: &str) -> bool {
    let mut parts = repo.split('/');
    !repo.eq_ignore_ascii_case("henrypp/memreduct")
        && repo.len() <= 160
        && (0..2).all(|_| {
            parts.next().is_some_and(|s| {
                !s.is_empty()
                    && !s.starts_with('.')
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            })
        })
        && parts.next().is_none()
}
pub fn repository() -> Option<&'static str> {
    Some(option_env!("MEMREDUCT_REPOSITORY").unwrap_or("hikiasi/memreduct-rust"))
        .filter(|s| valid_repo(s))
}
fn version(s: &str) -> Option<[u32; 3]> {
    let mut parts = s.split('.');
    let mut v = [0; 3];
    for component in &mut v {
        let n = parts.next()?;
        if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *component = n.parse().ok()?;
    }
    parts.next().is_none().then_some(v)
}
fn parse(repo: &str, location: &str) -> Outcome {
    let prefix = format!("https://github.com/{repo}/releases/tag/v.");
    let Some(tag) = location.trim().strip_prefix(&prefix) else {
        return Outcome::Error;
    };
    let Some(latest) = version(tag) else {
        return Outcome::Error;
    };
    if Some(latest) > version(env!("CARGO_PKG_VERSION")) {
        Outcome::New(tag.to_string())
    } else {
        Outcome::Current
    }
}
fn query(repo: &str) -> Outcome {
    // Windows' bundled curl reads only the redirect header, with no user curlrc.
    let mut buf = [0u16; 512];
    let len = unsafe { win32::GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if len == 0 || len >= buf.len() {
        return Outcome::Error;
    }
    let curl = std::path::PathBuf::from(win32::from_wide(&buf[..len])).join("curl.exe");
    let url = format!("https://github.com/{repo}/releases/latest");
    let output = std::process::Command::new(curl)
        .args([
            "-q",
            "--silent",
            "--head",
            "--proto",
            "=https",
            "--max-time",
            "12",
            "--output",
            "NUL",
            "--write-out",
            "%{redirect_url}",
            &url,
        ])
        .creation_flags(0x08000000)
        .output();
    match output {
        Ok(o) if o.status.success() => parse(repo, &String::from_utf8_lossy(&o.stdout)),
        _ => Outcome::Error,
    }
}
pub fn take() -> Option<(Outcome, bool)> {
    RESULT.lock().ok()?.take()
}
pub fn check(hwnd: win32::HWND, manual: bool) {
    let repo = repository();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    if !manual
        && (repo.is_none()
            || !config::get_bool("CheckUpdates", false)
            || now.saturating_sub(config::get_long("LastUpdateCheck", 0) as u64) < 86400)
    {
        return;
    }
    if CHECKING.swap(true, Ordering::AcqRel) {
        return;
    }
    let window = hwnd as usize;
    if std::thread::Builder::new()
        .name("release-check".into())
        .spawn(move || {
            let result = repo.map(query).unwrap_or(Outcome::Unavailable);
            if matches!(result, Outcome::New(_) | Outcome::Current) {
                config::set_long64("LastUpdateCheck", now);
            }
            if manual || matches!(result, Outcome::New(_)) {
                *RESULT.lock().unwrap_or_else(|e| e.into_inner()) = Some((result, manual));
                unsafe {
                    win32::PostMessageW(window as win32::HWND, MESSAGE, 0, 0);
                }
            }
            CHECKING.store(false, Ordering::Release);
        })
        .is_err()
    {
        CHECKING.store(false, Ordering::Release);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fork_only() {
        for bad in [
            "",
            "../bad",
            "henrypp/memreduct",
            "a/b/c",
            "a/b?url=x",
            "https://example.com",
        ] {
            assert!(!valid_repo(bad));
        }
        assert!(valid_repo("owner/repo"));
    }
    #[test]
    fn releases() {
        let repo = "owner/repo";
        let url = "https://github.com/owner/repo/releases/tag/";
        for tag in ["v99.1.1", "v.5.0.0-rc", "v.1.2", "v.1.2.3/other"] {
            assert_eq!(parse(repo, &format!("{url}{tag}")), Outcome::Error);
        }
        assert_eq!(parse(repo, &format!("{url}v.0.0.1")), Outcome::Current);
        assert_eq!(
            parse(repo, &format!("{url}v.99.0.0")),
            Outcome::New("99.0.0".into())
        );
        assert_eq!(
            parse("another/repo", &format!("{url}v.99.0.0")),
            Outcome::Error
        );
    }
}
