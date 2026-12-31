use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub show_music: bool,
    pub show_notifications: bool,
    pub show_devices: bool,
    pub show_pen: bool,
    pub show_water: bool,
    pub show_timer: bool,
    pub show_shortcuts: bool,
    pub show_shelf: bool,
    #[serde(default = "default_true")]
    pub show_clipboard: bool,
    #[serde(default = "default_true")]
    pub show_notes: bool,
    #[serde(default = "default_true")]
    pub show_camera: bool,
    /// Camera save folder; empty = Pictures\Brim default.
    #[serde(default)]
    pub camera_folder: String,
    /// v15 whole-notch style: classic|acrylic|glass|midnight|light|sunset
    pub style: String,
    /// v15 user-chosen program paths for Shortcuts page.
    pub shortcuts: Vec<String>,
    /// Timer page: custom countdown minutes, finish sound,
    /// pomodoro preset (0 = 25/5, 1 = 50/10). Persisted;
    /// a running timer itself does not survive restart.
    pub timer_minutes: u32,
    pub timer_sound: bool,
    pub pomodoro_preset: u32,
    pub accent: [u8; 3],
    /// v19: true once the user picks an accent color in
    /// Settings > Appearance; until then the style's own
    /// accent is used, so existing installs look unchanged.
    #[serde(default)]
    pub accent_explicit: bool,
    /// v19: file name (inside the config folder) of the user's
    /// idle/sleep GIF, copied there on upload. Empty = default
    /// mascot. `idle_gif_version` bumps on every upload/reset
    /// so the app reloads frames without a restart.
    #[serde(default)]
    pub idle_gif_name: String,
    #[serde(default)]
    pub idle_gif_version: u64,
    pub expanded_width: f32,
    pub expanded_height: f32,
    /// Seconds a new-notification peek stays visible. Default 1.0 (v9;
    /// v8 default 0.5 was too short to read).
    pub notification_peek_secs: f32,
    pub water_enabled: bool,
    pub water_interval_minutes: u32,
    pub start_with_windows: bool,
    pub mascot_idle_secs: u64,
    pub battery_peek: bool,
    pub mic_indicator: bool,
    /// Keep message text out of the pop-up (screen sharing).
    pub private_notifications: bool,
    /// Slide up into the top edge when idle (Notchi-style), reveal
    /// when the mouse touches the top-center edge. Default OFF
    /// (v14, user request); right-click retract always works.
    pub auto_hide: bool,
    /// True only when the user toggled auto-hide in Settings.
    /// v14 migration: configs saved by older versions carry
    /// auto_hide=true from the old default without the user ever
    /// choosing it; those are forced off on load.
    #[serde(default)]
    pub auto_hide_explicit: bool,
    pub auto_hide_delay_secs: f32,
    /// "windows" (follow Windows time format, default), "12h", "24h".
    pub clock_format: String,
}

fn default_true() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            show_music: true,
            show_notifications: true,
            show_devices: true,
            show_pen: true,
            show_water: true,
            show_timer: true,
            show_shortcuts: true,
            show_shelf: true,
            show_clipboard: true,
            show_notes: true,
            show_camera: true,
            camera_folder: String::new(),
            style: "classic".to_string(),
            shortcuts: Vec::new(),
            timer_minutes: 25,
            timer_sound: true,
            pomodoro_preset: 0,
            accent: [56, 189, 248],
            accent_explicit: false,
            idle_gif_name: String::new(),
            idle_gif_version: 0,
            expanded_width: crate::theme::EXPANDED_W,
            expanded_height: crate::theme::EXPANDED_H,
            notification_peek_secs: 1.0,
            water_enabled: true,
            water_interval_minutes: 30,
            start_with_windows: false,
            mascot_idle_secs: 90,
            battery_peek: true,
            mic_indicator: true,
            private_notifications: false,
            auto_hide: false,
            auto_hide_explicit: false,
            auto_hide_delay_secs: 5.0,
            clock_format: "windows".to_string(),
        }
    }
}

/// Settings live in %APPDATA%\TinyNotch so the installed app works
/// from any install folder and uninstall can clean up. Falls back to
/// next-to-exe (portable use) when APPDATA is unavailable.
pub fn config_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.is_empty() {
            return PathBuf::from(appdata).join("TinyNotch");
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.to_path_buf();
        }
    }
    PathBuf::from(".")
}

pub fn config_path() -> PathBuf {
    config_dir().join("tiny-notch.json")
}

/// Pen overlay state remembered across opens AND app restarts
/// (31 Dec 2026 user request: reopening the pen keeps the last
/// color). Kept in its own small file beside the config, not in
/// `Config`: the overlay runs on its own thread while the app
/// holds `Config` in memory, so writing the main config from the
/// overlay could be clobbered by (or clobber) a Settings save.
/// Same atomic temp-file + rename save as `Config::save`.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct PenState {
    /// Index into the overlay palette; 0 = clear red (220,38,38),
    /// the first-run default.
    pub color: usize,
    pub width: f32,
    pub eraser_size: f32,
}

impl Default for PenState {
    fn default() -> Self {
        Self {
            color: 0,
            width: 4.0,
            eraser_size: 100.0,
        }
    }
}

impl PenState {
    fn path() -> PathBuf {
        config_dir().join("pen-state.json")
    }
    pub fn load() -> Self {
        let mut state: Self = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        state.width = state.width.clamp(1.0, 16.0);
        state.eraser_size = state.eraser_size.clamp(20.0, 200.0);
        state
    }
    pub fn save(&self) {
        if let Err(e) = self.save_inner() {
            crate::log::error(&format!("pen state save failed: {e}"));
        }
    }
    fn save_inner(&self) -> std::io::Result<()> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, &path)
    }
}

/// Brim-local clipboard pins (31 Dec 2026): keys of pinned
/// history items ("<windows-id>:<content-hash>"), kept in
/// their own file like PenState. Windows' own Win+V pin state
/// is NOT exposed by the history API and is deliberately not
/// touched — the user asked for Brim's pin to be its own,
/// while the items themselves stay in sync with Windows.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardPins {
    pub keys: Vec<String>,
}

impl ClipboardPins {
    fn path() -> PathBuf {
        config_dir().join("clipboard-pins.json")
    }
    pub fn load() -> Self {
        let mut pins: Self = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        pins.keys.truncate(50);
        pins
    }
    pub fn save(&self) {
        let path = Self::path();
        let write = (|| -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let text = serde_json::to_string_pretty(self)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            let tmp = path.with_extension("json.tmp");
            {
                use std::io::Write;
                let mut f = std::fs::File::create(&tmp)?;
                f.write_all(text.as_bytes())?;
                f.sync_all()?;
            }
            std::fs::rename(&tmp, &path)
        })();
        if let Err(e) = write {
            crate::log::error(&format!("clipboard pins save failed: {e}"));
        }
    }
}

/// Where the uploaded idle GIF lives (copied into app data so
/// it keeps working if the original file moves).
pub fn idle_gif_path(cfg: &Config) -> Option<PathBuf> {
    if cfg.idle_gif_name.is_empty() {
        None
    } else {
        if cfg.idle_gif_name.contains(['/', '\\']) || cfg.idle_gif_name.contains("..") {
            None
        } else {
            Some(config_dir().join(&cfg.idle_gif_name))
        }
    }
}

/// Pre-rename (v18 and older, "Tony Notch") settings locations,
/// read once on first Brim run so no settings are lost.
fn legacy_config_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.is_empty() {
            v.push(
                PathBuf::from(&appdata)
                    .join("TonyNotch")
                    .join("tony-notch.json"),
            );
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            v.push(dir.join("tony-notch.json"));
            v.push(dir.join("tiny-notch.json"));
        }
    }
    v
}

impl Config {
    pub fn load() -> Self {
        // Corrupt-config preservation (audit R-1): if the file
        // exists but does not parse, move it aside as
        // tiny-notch.json.bad instead of silently defaulting
        // over it — the user's settings stay recoverable and
        // the failure is visible in the log.
        if let Ok(raw) = std::fs::read_to_string(config_path()) {
            if serde_json::from_str::<Self>(&raw).is_err() {
                let bad = config_path().with_extension("json.bad");
                crate::log::warn("config file did not parse; preserved as tiny-notch.json.bad");
                let _ = std::fs::rename(config_path(), &bad);
            }
        }
        let mut cfg: Self = std::fs::read_to_string(config_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .or_else(|| {
                // Migrate pre-rename Tony Notch settings (and the
                // old next-to-exe file) so nothing is lost.
                for legacy in legacy_config_paths() {
                    if legacy == config_path() {
                        continue;
                    }
                    if let Some(cfg) = std::fs::read_to_string(&legacy)
                        .ok()
                        .and_then(|s| serde_json::from_str(&s).ok())
                    {
                        return Some(cfg);
                    }
                }
                None
            })
            .unwrap_or_default();
        // v9 migration: 0.5 was the old untouched default; the
        // user asked for ~1s. A deliberately chosen 0.5 in
        // Settings will be bumped once to 1.0 — acceptable, and
        // the slider still goes down to 0.5 afterwards.
        if (cfg.notification_peek_secs - 0.5).abs() < 0.001 {
            cfg.notification_peek_secs = 1.0;
        }
        // v14: auto-hide defaults OFF. Older configs saved the
        // old default (true) even when the user never touched
        // the toggle, so only an explicit Settings choice keeps it.
        if !cfg.auto_hide_explicit {
            cfg.auto_hide = false;
        }
        // v15 revision: pages felt cramped at the old 420x244
        // default; untouched defaults grow to the roomier size.
        if (cfg.expanded_width - 420.0).abs() < 0.5 && (cfg.expanded_height - 244.0).abs() < 0.5 {
            cfg.expanded_width = crate::theme::EXPANDED_W;
            cfg.expanded_height = crate::theme::EXPANDED_H;
        }
        cfg.clamp();
        cfg
    }
    /// Keep sizes in the v3 range even if an old config stored bigger.
    pub fn clamp(&mut self) {
        self.expanded_width = self.expanded_width.clamp(360.0, 560.0);
        self.expanded_height = self.expanded_height.clamp(200.0, 400.0);
        self.notification_peek_secs = self.notification_peek_secs.clamp(0.5, 5.0);
        self.water_interval_minutes = self.water_interval_minutes.clamp(5, 180);
        self.auto_hide_delay_secs = self.auto_hide_delay_secs.clamp(2.0, 30.0);
        self.timer_minutes = self.timer_minutes.clamp(1, 480);
        self.pomodoro_preset = self.pomodoro_preset.min(1);
    }
    /// Atomic save (audit R-1): serialize, write to a temp
    /// file in the same directory, flush, then rename over the
    /// real file. A crash/shutdown mid-write can no longer
    /// truncate tiny-notch.json and wipe every setting; the
    /// last valid config stays until the new one is complete.
    /// Failures are logged, never silently discarded.
    pub fn save(&self) {
        if let Err(e) = self.save_inner() {
            crate::log::error(&format!("config save failed: {e}"));
        }
    }
    /// Explicit shutdown flush (audit R-5): same atomic,
    /// fsync'd write as `save`, called from tray Quit and
    /// eframe's on_exit so the last settings change is on
    /// disk even if a save was somehow skipped, and the log
    /// shows shutdown reached the flush.
    pub fn flush(&self) {
        self.save();
        crate::log::info("config flushed on shutdown");
    }
    fn save_inner(&self) -> std::io::Result<()> {
        let path = config_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
        }
        // rename is atomic on the same volume (Windows
        // MoveFileEx with REPLACE_EXISTING via std).
        std::fs::rename(&tmp, &path)
    }
}

/// Brim-captured clipboard history (31 Dec 2026 fix): the
/// WinRT history API denies unpackaged apps on his PC, so
/// every copy is also captured via AddClipboardFormatListener
/// and persisted here (clipboard-history.json) — text, HTML/
/// RTF raw payloads and image PNGs base64'd, file paths as
/// strings. Caps keep the file bounded: 25 entries, images
/// dropped oldest-first past ~8 MB total.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoredClip {
    pub text: Option<String>,
    pub html_b64: Option<String>,
    pub rtf_b64: Option<String>,
    pub image_b64: Option<String>,
    pub files: Vec<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardHistory {
    pub entries: Vec<StoredClip>,
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub fn b64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        out.push(B64[(b[0] >> 2) as usize] as char);
        out.push(B64[(((b[0] & 3) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64[(((b[1] & 15) << 2) | (b[2] >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[(b[2] & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}
pub fn b64_decode(text: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let bytes: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let pad = chunk.iter().filter(|&&c| c == b'=').count();
        if pad > 2 {
            return None;
        }
        let mut n: u32 = 0;
        for &c in chunk {
            n = (n << 6) | if c == b'=' { 0 } else { val(c)? };
        }
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Some(out)
}

impl From<&crate::state::CapturedClip> for StoredClip {
    fn from(c: &crate::state::CapturedClip) -> Self {
        Self {
            text: c.text.clone(),
            html_b64: c.html.as_deref().map(b64_encode),
            rtf_b64: c.rtf.as_deref().map(b64_encode),
            image_b64: c.image_png.as_deref().map(b64_encode),
            files: c.files.clone(),
        }
    }
}
impl From<&StoredClip> for crate::state::CapturedClip {
    fn from(s: &StoredClip) -> Self {
        Self {
            text: s.text.clone(),
            html: s.html_b64.as_deref().and_then(b64_decode),
            rtf: s.rtf_b64.as_deref().and_then(b64_decode),
            image_png: s.image_b64.as_deref().and_then(b64_decode),
            files: s.files.clone(),
        }
    }
}

impl ClipboardHistory {
    fn path() -> PathBuf {
        config_dir().join("clipboard-history.json")
    }
    pub fn load() -> Vec<crate::state::CapturedClip> {
        let stored: Self = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        stored
            .entries
            .iter()
            .map(crate::state::CapturedClip::from)
            .filter(|c| !c.is_empty())
            .take(25)
            .collect()
    }
    pub fn save(entries: &[crate::state::CapturedClip]) {
        // Bound total image payload: strip images from the
        // oldest entries first (text/files still restore).
        let mut stored: Vec<StoredClip> = entries.iter().take(25).map(StoredClip::from).collect();
        let mut total: usize = stored
            .iter()
            .map(|e| e.image_b64.as_ref().map_or(0, |s| s.len()))
            .sum();
        for e in stored.iter_mut().rev() {
            if total <= 11_000_000 {
                break;
            }
            if let Some(img) = e.image_b64.take() {
                total -= img.len();
            }
        }
        let history = Self { entries: stored };
        let path = Self::path();
        let write = (|| -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let text = serde_json::to_string(&history)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            let tmp = path.with_extension("json.tmp");
            {
                use std::io::Write;
                let mut f = std::fs::File::create(&tmp)?;
                f.write_all(text.as_bytes())?;
                f.sync_all()?;
            }
            std::fs::rename(&tmp, &path)
        })();
        if let Err(e) = write {
            crate::log::error(&format!("clipboard history save failed: {e}"));
        }
    }
}

/// Deleted-clipboard tombstones (1 Jan 2027): content the
/// user deleted in Brim must not reappear from a refresh
/// re-read or the WinRT merge. Persisted like pins/history.
/// A genuine new copy of the same content clears its
/// tombstone in the worker (re-copy brings it back).
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoredTombstone {
    pub hashes: Vec<String>,
    pub kind: String,
    pub preview_norm: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardDeleted {
    pub entries: Vec<StoredTombstone>,
}

impl ClipboardDeleted {
    fn path() -> PathBuf {
        config_dir().join("clipboard-deleted.json")
    }
    pub fn load() -> Vec<crate::state::ClipTombstone> {
        let stored: Self = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        stored
            .entries
            .iter()
            .take(100)
            .map(|e| crate::state::ClipTombstone {
                hashes: e
                    .hashes
                    .iter()
                    .filter_map(|h| u64::from_str_radix(h, 16).ok())
                    .filter(|h| *h != 0)
                    .collect(),
                kind: match e.kind.as_str() {
                    "text" => Some(crate::state::ClipKind::Text),
                    "image" => Some(crate::state::ClipKind::Image),
                    "files" => Some(crate::state::ClipKind::Files),
                    "other" => Some(crate::state::ClipKind::Other),
                    _ => None,
                },
                preview_norm: e.preview_norm.clone(),
            })
            .filter(|t| !t.hashes.is_empty() || !t.preview_norm.is_empty())
            .collect()
    }
    pub fn save(entries: &[crate::state::ClipTombstone]) {
        let stored = Self {
            entries: entries
                .iter()
                .take(100)
                .map(|t| StoredTombstone {
                    hashes: t.hashes.iter().map(|h| format!("{h:x}")).collect(),
                    kind: match t.kind {
                        Some(crate::state::ClipKind::Text) => "text".into(),
                        Some(crate::state::ClipKind::Image) => "image".into(),
                        Some(crate::state::ClipKind::Files) => "files".into(),
                        Some(crate::state::ClipKind::Other) => "other".into(),
                        None => String::new(),
                    },
                    preview_norm: t.preview_norm.clone(),
                })
                .collect(),
        };
        let path = Self::path();
        let write = (|| -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let text = serde_json::to_string(&stored)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            let tmp = path.with_extension("json.tmp");
            {
                use std::io::Write;
                let mut f = std::fs::File::create(&tmp)?;
                f.write_all(text.as_bytes())?;
                f.sync_all()?;
            }
            std::fs::rename(&tmp, &path)
        })();
        if let Err(e) = write {
            crate::log::error(&format!("clipboard deleted save failed: {e}"));
        }
    }
}

/// Quick Notes store (1 Jan 2027): notes + reminders in
/// notes.json, atomic save like pins/history.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoredNote {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub pinned: bool,
    pub reminder_unix: Option<i64>,
    pub updated_unix: i64,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NotesStore {
    pub notes: Vec<StoredNote>,
}
impl NotesStore {
    fn path() -> PathBuf {
        config_dir().join("notes.json")
    }
    pub fn load() -> Vec<crate::state::Note> {
        let stored: Self = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        stored
            .notes
            .into_iter()
            .take(200)
            .map(|n| crate::state::Note {
                id: n.id,
                title: n.title,
                body: n.body,
                pinned: n.pinned,
                reminder_unix: n.reminder_unix,
                updated_unix: n.updated_unix,
            })
            .collect()
    }
    pub fn save(notes: &[crate::state::Note]) {
        let stored = Self {
            notes: notes
                .iter()
                .take(200)
                .map(|n| StoredNote {
                    id: n.id,
                    title: n.title.clone(),
                    body: n.body.clone(),
                    pinned: n.pinned,
                    reminder_unix: n.reminder_unix,
                    updated_unix: n.updated_unix,
                })
                .collect(),
        };
        let path = Self::path();
        let write = (|| -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let text = serde_json::to_string_pretty(&stored)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            let tmp = path.with_extension("json.tmp");
            {
                use std::io::Write;
                let mut f = std::fs::File::create(&tmp)?;
                f.write_all(text.as_bytes())?;
                f.sync_all()?;
            }
            std::fs::rename(&tmp, &path)
        })();
        if let Err(e) = write {
            crate::log::error(&format!("notes save failed: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auto_hide_defaults_off() {
        let cfg = Config::default();
        assert!(!cfg.auto_hide);
        assert!(!cfg.auto_hide_explicit);
        assert!(cfg.show_notifications);
    }
    #[test]
    fn config_roundtrip_preserves_fields() {
        let cfg = Config {
            style: "glass".to_string(),
            ..Default::default()
        };
        let text = serde_json::to_string_pretty(&cfg).unwrap();
        let back: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(back.style, "glass");
    }
    #[test]
    fn pen_state_defaults_and_roundtrip() {
        // First run: clear red (palette index 0), width 4, eraser 100.
        let d = PenState::default();
        assert_eq!(d.color, 0);
        assert_eq!(d.width, 4.0);
        assert_eq!(d.eraser_size, 100.0);
        let state = PenState {
            color: 1,
            width: 7.0,
            eraser_size: 60.0,
        };
        let text = serde_json::to_string_pretty(&state).unwrap();
        let back: PenState = serde_json::from_str(&text).unwrap();
        assert_eq!(back.color, 1);
        assert_eq!(back.width, 7.0);
        assert_eq!(back.eraser_size, 60.0);
        // Partial/old file fills the rest from defaults.
        let partial: PenState = serde_json::from_str(r#"{"color":3}"#).unwrap();
        assert_eq!(partial.color, 3);
        assert_eq!(partial.width, 4.0);
    }
    #[test]
    fn old_config_without_explicit_flag_parses() {
        // Pre-v14 config JSON has no auto_hide_explicit field.
        let cfg: Config = serde_json::from_str(r#"{"auto_hide":true}"#).unwrap();
        assert!(cfg.auto_hide);
        assert!(!cfg.auto_hide_explicit); // load() forces it off
    }
    #[test]
    fn b64_roundtrip_and_rejects_garbage() {
        for data in [
            &b""[..],
            b"f",
            b"fo",
            b"foo",
            b"hello world",
            &[0u8, 255, 1, 254, 2][..],
        ] {
            assert_eq!(b64_decode(&b64_encode(data)).as_deref(), Some(data));
        }
        assert_eq!(b64_decode("!!!"), None);
        assert_eq!(b64_decode("abc"), None);
    }
    #[test]
    fn clipboard_history_entry_roundtrip() {
        let clip = crate::state::CapturedClip {
            text: Some("héllo".into()),
            html: Some(b"<b>x</b>".to_vec()),
            rtf: None,
            image_png: Some(vec![137, 80, 78, 71]),
            files: vec![r"C:\a\b.txt".into()],
        };
        let stored = StoredClip::from(&clip);
        let text = serde_json::to_string(&stored).unwrap();
        let back: StoredClip = serde_json::from_str(&text).unwrap();
        assert_eq!(crate::state::CapturedClip::from(&back), clip);
    }

    #[test]
    fn clipboard_deleted_roundtrip() {
        let stored = StoredTombstone {
            hashes: vec!["abc123".into()],
            kind: "text".into(),
            preview_norm: "hello world".into(),
        };
        let text = serde_json::to_string(&stored).unwrap();
        let back: StoredTombstone = serde_json::from_str(&text).unwrap();
        assert_eq!(back.hashes, vec!["abc123".to_string()]);
        assert_eq!(back.preview_norm, "hello world");
    }
}
