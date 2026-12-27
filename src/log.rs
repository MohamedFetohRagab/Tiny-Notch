//! Tiny file logger (Stage 1, audit R-2). No new dependency:
//! appends timestamped lines to `%APPDATA%\TinyNotch\log.txt`
//! (same folder as config), capped by simple rotation to
//! `log.old.txt` at 256 KiB so it can never grow unbounded.
//!
//! Privacy rule: log operational facts only (startup, config
//! save/load failures, worker start/failure, API error codes).
//! Never log notification text, lyrics queries, file paths the
//! user picked, or shortcut paths.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_BYTES: u64 = 256 * 1024;

static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    crate::config::config_dir().join("log.txt")
}

/// Open (or rotate) the log file. Safe to call once at startup;
/// failures are silent by necessity — there is nowhere left to
/// report them, and logging must never block the app starting.
pub fn init() {
    let path = log_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > MAX_BYTES {
            let old = path.with_file_name("log.old.txt");
            let _ = std::fs::remove_file(&old);
            let _ = std::fs::rename(&path, &old);
        }
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok();
    if let Ok(mut slot) = FILE.lock() {
        *slot = file;
    }
}

fn write_line(level: &str, msg: &str) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // UTC clock from epoch seconds; date math kept trivial —
    // the log is for ordering events, not wall-clock display.
    let (h, m, s) = ((secs / 3600) % 24, (secs / 60) % 60, secs % 60);
    if let Ok(mut slot) = FILE.lock() {
        if let Some(f) = slot.as_mut() {
            let _ = writeln!(f, "{h:02}:{m:02}:{s:02}Z [{level}] {msg}");
            let _ = f.flush();
        }
    }
}

pub fn info(msg: &str) {
    write_line("INFO", msg);
}
pub fn warn(msg: &str) {
    write_line("WARN", msg);
}
pub fn error(msg: &str) {
    write_line("ERROR", msg);
}

/// Install a panic hook that records the panic location/message
/// before the default hook runs. With `panic = "abort"` this is
/// the only evidence a crash leaves behind.
pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "unknown".to_string());
        error(&format!("panic at {loc}: {info}"));
        default_hook(info);
    }));
}
