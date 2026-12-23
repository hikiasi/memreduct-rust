//! Lightweight debug logging to `memreduct_debug.log`.

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config;

static LOCK: Mutex<()> = Mutex::new(());

pub fn log_line(function: &str, detail: &str) {
    if !config::get_bool("LogCleanResults", false) && !cfg!(debug_assertions) {
        // Most diagnostic messages are only useful with logging enabled.
        return;
    }
    let _guard = match LOCK.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    static PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    let path = PATH.get_or_init(config::log_path);
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!("[{seconds}] {function}: {detail}\r\n");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}
