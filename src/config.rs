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
    /// v21: show synced lyrics (LRCLIB) on the music page.
    /// On by default (user request); turning it off stops all
    /// lyrics requests.
    #[serde(default = "default_true")]
    pub show_lyrics: bool,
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
            auto_hide: false,
            auto_hide_explicit: false,
            auto_hide_delay_secs: 5.0,
            clock_format: "windows".to_string(),
            show_lyrics: true,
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
/// read once on first Tiny Notch run so no settings are lost.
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
            show_lyrics: false,
            ..Default::default()
        };
        let text = serde_json::to_string_pretty(&cfg).unwrap();
        let back: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(back.style, "glass");
        assert!(!back.show_lyrics);
    }
    #[test]
    fn old_config_without_explicit_flag_parses() {
        // Pre-v14 config JSON has no auto_hide_explicit field.
        let cfg: Config = serde_json::from_str(r#"{"auto_hide":true}"#).unwrap();
        assert!(cfg.auto_hide);
        assert!(!cfg.auto_hide_explicit); // load() forces it off
    }
}
