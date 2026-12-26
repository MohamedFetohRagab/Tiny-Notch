#[derive(Clone, Default)]
pub struct MediaState {
    pub has_session: bool,
    pub title: String,
    pub artist: String,
    pub source_app: String,
    pub playing: bool,
    pub thumbnail_png: Option<Vec<u8>>,
    pub thumbnail_key: String,
    /// Playback position / total length in seconds, when the session
    /// reports a timeline (0 = unknown).
    pub position_secs: f64,
    pub duration_secs: f64,
    /// Session allows changing playback position (seek bar drag).
    pub seek_enabled: bool,
    /// When this snapshot arrived (v12): the seek bar extrapolates
    /// position from here while playing, so it moves instantly and
    /// smoothly instead of stepping once per poll.
    pub received_at: Option<std::time::Instant>,
}

#[derive(Clone)]
pub struct NotifItem {
    pub id: u32,
    pub app: String,
    pub title: String,
    pub body: String,
    pub time_hhmm: String,
    /// Real app logo PNG from Windows, when it provides one.
    pub icon_png: Option<Vec<u8>>,
    /// AppUserModelId for click-to-open activation (v16).
    pub app_id: String,
}

#[derive(Clone, Default)]
pub struct NotifState {
    pub access_allowed: bool,
    pub access_checked: bool,
    pub items: Vec<NotifItem>,
    /// Truthful diagnostic shown on the page when empty/denied
    /// (v15 rewrite): e.g. access status, last error, count seen.
    pub diagnostic: String,
}

#[derive(Clone)]
pub struct DeviceItem {
    pub name: String,
    pub kind: String, // "Bluetooth" / "Bluetooth LE"
    pub battery: Option<u8>,
}

#[derive(Clone)]
pub enum SysEvent {
    Volume { level: f32, muted: bool },
    Brightness { level: f32 },
    CapsLock(bool),
    NumLock(bool),
    Layout(String),
    Battery { percent: Option<u8>, charging: bool, low: bool },
    MicInUse(bool),
}

pub enum MediaCmd {
    PlayPause,
    Next,
    Previous,
    /// Seek to absolute position in seconds (from track start).
    Seek(f64),
}

pub enum NotifCmd {
    Open { app_id: String, app: String },
    Dismiss(u32),
    ClearAll,
}

/// Devices thread control: refresh now (page just opened) and
/// poll fast while the Devices page is visible.
pub enum DeviceCmd {
    Refresh,
    SetFast(bool),
}

/// Commands coming from the system-tray icon menu.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TrayCmd {
    OpenSettings,
    ToggleVisible,
    Quit,
}

/// Pure notification-list logic (v15), unit-tested on Linux:
/// which ids are new (peek), and dismissed-id pruning so a
/// reused Windows id is never suppressed forever.
pub fn fresh_notif_ids(
    known: &std::collections::HashSet<u32>,
    items: &[NotifItem],
) -> Vec<u32> {
    items.iter().map(|i| i.id).filter(|id| !known.contains(id)).collect()
}

pub fn prune_dismissed(
    dismissed: &mut std::collections::HashSet<u32>,
    items: &[NotifItem],
) {
    let present: std::collections::HashSet<u32> = items.iter().map(|i| i.id).collect();
    dismissed.retain(|id| present.contains(id));
}

#[cfg(test)]
mod notif_logic_tests {
    use super::*;
    fn item(id: u32) -> NotifItem {
        NotifItem { id, app: "WhatsApp".into(), title: "Hi".into(), body: String::new(), time_hhmm: String::new(), icon_png: None, app_id: String::new() }
    }
    #[test]
    fn fresh_detection() {
        let known: std::collections::HashSet<u32> = [1, 2].into_iter().collect();
        assert_eq!(fresh_notif_ids(&known, &[item(2), item(3)]), vec![3]);
        assert!(fresh_notif_ids(&known, &[item(1)]).is_empty());
    }
    #[test]
    fn dismissed_pruned_when_gone() {
        let mut d: std::collections::HashSet<u32> = [5, 9].into_iter().collect();
        prune_dismissed(&mut d, &[item(5)]);
        assert_eq!(d, [5].into_iter().collect());
    }
}
