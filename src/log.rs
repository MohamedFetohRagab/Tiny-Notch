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
const MAX_MSG_CHARS: usize = 512;

/// Rotate once the log grows past the cap (checked at startup).
fn should_rotate(len: u64) -> bool {
    len > MAX_BYTES
}

/// One physical log line: embedded newlines in a message (e.g.
/// from an OS error string) must not forge extra log entries,
/// and a runaway message must not fill the file in one write.
fn single_line(msg: &str) -> String {
    let mut out = String::with_capacity(msg.len().min(MAX_MSG_CHARS * 4));
    for c in msg.chars().take(MAX_MSG_CHARS) {
        out.push(if c == '\n' || c == '\r' { ' ' } else { c });
    }
    out
}

/// `HH:MM:SSZ [LEVEL] message` from epoch seconds. UTC clock;
/// date math kept trivial — the log is for ordering events,
/// not wall-clock display.
fn format_line(secs: u64, level: &str, msg: &str) -> String {
    let (h, m, s) = ((secs / 3600) % 24, (secs / 60) % 60, secs % 60);
    format!("{h:02}:{m:02}:{s:02}Z [{level}] {}", single_line(msg))
}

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
        if should_rotate(meta.len()) {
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
    if let Ok(mut slot) = FILE.lock() {
        if let Some(f) = slot.as_mut() {
            let _ = writeln!(f, "{}", format_line(secs, level, msg));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc_clock_with_padding() {
        assert_eq!(format_line(0, "INFO", "start"), "00:00:00Z [INFO] start");
        assert_eq!(
            format_line(3_661, "WARN", "careful"),
            "01:01:01Z [WARN] careful"
        );
        assert_eq!(
            format_line(86_399, "ERROR", "late"),
            "23:59:59Z [ERROR] late"
        );
        // Wraps at midnight; the date is deliberately not shown.
        assert_eq!(format_line(86_400, "INFO", "next"), "00:00:00Z [INFO] next");
    }

    #[test]
    fn messages_cannot_forge_log_lines() {
        let line = format_line(0, "INFO", "real\n00:00:00Z [ERROR] forged\r\nmore");
        assert!(!line.contains('\n'));
        assert!(!line.contains('\r'));
        assert!(line.contains("real 00:00:00Z [ERROR] forged  more"));
    }

    #[test]
    fn long_messages_are_capped() {
        let msg = "x".repeat(MAX_MSG_CHARS + 1_000);
        assert_eq!(single_line(&msg).chars().count(), MAX_MSG_CHARS);
        // Cap counts chars, not bytes: multibyte text stays valid.
        let msg = "🎵".repeat(MAX_MSG_CHARS + 10);
        assert_eq!(single_line(&msg).chars().count(), MAX_MSG_CHARS);
        assert_eq!(single_line("short"), "short");
        assert_eq!(single_line(""), "");
    }

    #[test]
    fn rotation_threshold() {
        assert!(!should_rotate(0));
        assert!(!should_rotate(MAX_BYTES));
        assert!(should_rotate(MAX_BYTES + 1));
    }
}
