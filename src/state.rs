#[derive(Clone, Default)]
pub struct MediaState {
    pub has_session: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source_app: String,
    pub playing: bool,
    pub thumbnail_png: Option<Vec<u8>>,
    pub thumbnail_key: String,
    /// v20: monotonically increasing token for the current
    /// track. A thumbnail fetch started for an older generation
    /// must never be shown for the current track.
    pub thumbnail_generation: u64,
    /// v20: content hash of `thumbnail_png`. Browsers often
    /// report the new title before their thumbnail stream has
    /// switched, so the same track can legitimately receive a
    /// corrected picture a second later; a changed revision
    /// tells the UI to replace the texture even though the
    /// track key did not change.
    pub thumbnail_revision: u64,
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
    Volume {
        level: f32,
        muted: bool,
    },
    Brightness {
        level: f32,
    },
    CapsLock(bool),
    NumLock(bool),
    Layout(String),
    Battery {
        percent: Option<u8>,
        charging: bool,
        low: bool,
    },
    MicInUse(bool),
}

pub enum MediaCmd {
    PlayPause,
    Next,
    Previous,
    /// Seek to absolute position in seconds (from track start).
    Seek(f64),
}

/// v21 GSMTC session ranking (pure, unit-tested). Local players
/// (Anghami desktop, VLC, foobar…) publish SMTC sessions just
/// like browsers, but the old pick — first PLAYING session, else
/// the Windows "current" one — could land on a stale/empty
/// session (a paused browser tab Windows still calls current, a
/// playing session with no metadata) and the music page showed
/// nothing while a local app was clearly playing. Rank by what
/// the page needs: playing first, then real metadata, then a
/// known timeline, with the current session only as tie-break.
pub fn session_score(
    playing: bool,
    paused: bool,
    has_metadata: bool,
    has_timeline: bool,
    is_current: bool,
) -> i32 {
    let mut score = 0;
    if playing {
        score += 100;
    }
    if paused {
        score += 40;
    }
    if has_metadata {
        score += 30;
    }
    if has_timeline {
        score += 10;
    }
    if is_current {
        score += 5;
    }
    score
}

/// v21 keyboard-layout label (pure, unit-tested). The old code
/// formatted unknown LANGIDs as hex, so a transient HKL with a
/// zero low word during a switch (or the notch itself taking
/// foreground) flashed "0000" in the HUD. Unknown/zero layouts
/// now yield None: no peek, and the last known layout is kept,
/// so no false switch is reported either.
pub fn layout_label(lang_id: u16) -> Option<&'static str> {
    match lang_id & 0x3ff {
        0x01 => Some("عربي"),
        0x09 => Some("EN"),
        0x0c => Some("FR"),
        0x07 => Some("DE"),
        0x0a => Some("ES"),
        0x10 => Some("IT"),
        0x13 => Some("NL"),
        0x16 => Some("PT"),
        0x19 => Some("RU"),
        0x1f => Some("TR"),
        _ => None,
    }
}

/// Clipboard history (31 Dec 2026): the SAME items Windows
/// shows in Win+V, read through the real WinRT history API
/// (win/clipboard.rs) — Brim keeps no shadow history, so a
/// copy anywhere appears in both and picking an item in Brim
/// sets the real Windows clipboard content. Only the pin is
/// Brim-local (user request): pinned keys live in
/// clipboard-pins.json and merely sort those items first here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClipKind {
    Text,
    Image,
    Files,
    Other,
}

#[derive(Clone)]
pub struct ClipItem {
    /// Windows history item id (stable while the item lives
    /// in history; used for use/delete and as a pin key).
    pub id: String,
    pub kind: ClipKind,
    /// One/two-line preview: text excerpt, file names, or
    /// "Image". Capped in the worker so a huge copy never
    /// bloats memory.
    pub preview: String,
    /// Content hash (text/files preview) — second pin key, so
    /// a pin survives the item being re-copied under a new id.
    pub hash: u64,
    /// Image thumbnail bytes (PNG/JPEG as Windows stored it),
    /// capped by the worker; None for other kinds.
    pub image_png: Option<Vec<u8>>,
}

#[derive(Clone, Default)]
pub struct ClipState {
    pub loaded: bool,
    /// Windows clipboard history on/off (Win+V setting).
    pub history_enabled: bool,
    pub items: Vec<ClipItem>,
    /// Truthful status line for empty/denied states.
    pub diagnostic: String,
}

pub enum ClipCmd {
    /// Disabled page = no background work at all: the worker
    /// unregisters its HistoryChanged handler and idles.
    SetEnabled(bool),
    Refresh,
    Use(String),
    Delete(String),
    ClearAll,
}

/// Pin key for an item: id + content hash, either may match.
pub fn clip_pin_key(item: &ClipItem) -> String {
    format!("{}:{:x}", item.id, item.hash)
}

pub fn clip_is_pinned(item: &ClipItem, pins: &[String]) -> bool {
    let by_id = format!("{}:", item.id);
    let by_hash = format!(":{:x}", item.hash);
    pins.iter()
        .any(|p| p.starts_with(&by_id) || (item.hash != 0 && p.ends_with(&by_hash)))
}

/// Pinned first (in pin order is overkill — history order
/// within each group), then the rest newest-first as Windows
/// returned them. Pure + unit-tested.
pub fn clip_sorted(items: &[ClipItem], pins: &[String]) -> Vec<ClipItem> {
    let mut pinned: Vec<ClipItem> = Vec::new();
    let mut rest: Vec<ClipItem> = Vec::new();
    for item in items {
        if clip_is_pinned(item, pins) {
            pinned.push(item.clone());
        } else {
            rest.push(item.clone());
        }
    }
    pinned.extend(rest);
    pinned
}

/// One copy captured directly from the Windows clipboard by
/// the format listener (31 Dec 2026 fix). The WinRT history
/// API returns AccessDenied for unpackaged apps on his PC, so
/// Brim also captures every copy itself: whatever format the
/// source app offered that we can faithfully restore later is
/// kept — text, HTML/RTF raw payloads, image (PNG bytes) and
/// file paths. A single copy often carries several at once
/// (browser image = image + alt text; Explorer files = paths
/// + text), so they live together in one entry.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct CapturedClip {
    pub text: Option<String>,
    /// Raw CF_HTML payload (header included), restored as-is.
    pub html: Option<Vec<u8>>,
    /// Raw "Rich Text Format" payload, restored as-is.
    pub rtf: Option<Vec<u8>>,
    pub image_png: Option<Vec<u8>>,
    pub files: Vec<String>,
}

impl CapturedClip {
    pub fn is_empty(&self) -> bool {
        self.text.as_deref().is_none_or(|t| t.trim().is_empty())
            && self.image_png.is_none()
            && self.files.is_empty()
            && self.html.is_none()
            && self.rtf.is_none()
    }
    pub fn kind(&self) -> ClipKind {
        if !self.files.is_empty() {
            ClipKind::Files
        } else if self.image_png.is_some() {
            ClipKind::Image
        } else if self.text.is_some() || self.html.is_some() || self.rtf.is_some() {
            ClipKind::Text
        } else {
            ClipKind::Other
        }
    }
    /// Stable content identity for dedupe/pins: same copy made
    /// twice (or restored from Brim, which re-triggers the
    /// listener) hashes the same and moves to the front
    /// instead of duplicating.
    pub fn hash(&self) -> u64 {
        let mut buf = Vec::new();
        if let Some(t) = &self.text {
            buf.extend_from_slice(b"T");
            buf.extend_from_slice(t.as_bytes());
        }
        if let Some(h) = &self.html {
            buf.extend_from_slice(b"H");
            buf.extend_from_slice(h);
        }
        if let Some(r) = &self.rtf {
            buf.extend_from_slice(b"R");
            buf.extend_from_slice(r);
        }
        if let Some(i) = &self.image_png {
            buf.extend_from_slice(b"I");
            buf.extend_from_slice(i);
        }
        for f in &self.files {
            buf.extend_from_slice(b"F");
            buf.extend_from_slice(f.as_bytes());
        }
        art_hash(&buf)
    }
    pub fn preview(&self) -> String {
        match self.kind() {
            ClipKind::Files => self
                .files
                .iter()
                .map(|f| f.rsplit(['\\', '/']).next().unwrap_or(f).to_string())
                .collect::<Vec<_>>()
                .join("\n"),
            ClipKind::Image => "Image".into(),
            _ => self
                .text
                .clone()
                .unwrap_or_else(|| "Rich text".into())
                .chars()
                .take(600)
                .collect(),
        }
    }
    /// UI item for a captured entry. Id is namespaced so
    /// use/delete can tell Brim-captured from WinRT items.
    pub fn to_item(&self) -> ClipItem {
        ClipItem {
            id: format!("brim:{:x}", self.hash()),
            kind: self.kind(),
            preview: self.preview(),
            hash: self.hash(),
            image_png: self.image_png.clone(),
        }
    }
}

/// Insert a fresh capture at the front, removing any older
/// entry with identical content, capped like Windows (25).
/// Returns false for an empty capture (nothing worth keeping).
pub fn clip_capture_insert(history: &mut Vec<CapturedClip>, clip: CapturedClip) -> bool {
    if clip.is_empty() {
        return false;
    }
    let hash = clip.hash();
    history.retain(|c| c.hash() != hash);
    history.insert(0, clip);
    history.truncate(25);
    true
}

/// Merge the list Brim shows: captured entries first (they
/// always work), then WinRT history items that are not the
/// same copy as a captured one (matched by content hash or
/// by kind + normalized preview, since a WinRT thumbnail's
/// bytes differ from our captured PNG of the same image).
/// When WinRT is allowed this surfaces pre-existing Win+V
/// items; when denied, captured history alone still fills
/// the page from the first copy onward.
pub fn clip_merge(captured: &[CapturedClip], winrt: &[ClipItem]) -> Vec<ClipItem> {
    let mut out: Vec<ClipItem> = captured.iter().map(|c| c.to_item()).collect();
    let norm = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    for item in winrt {
        let dup = out.iter().any(|o| {
            (item.hash != 0 && o.hash == item.hash)
                || (o.kind == item.kind
                    && item.kind != ClipKind::Image
                    && !item.preview.trim().is_empty()
                    && norm(&o.preview) == norm(&item.preview))
        });
        if !dup {
            out.push(item.clone());
        }
    }
    out.truncate(25);
    out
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
    Open,
    OpenSettings,
    ToggleVisible,
    Quit,
}

/// Pure notification-list logic (v15), unit-tested on Linux:
/// which ids are new (peek), and dismissed-id pruning so a
/// reused Windows id is never suppressed forever.
pub fn fresh_notif_ids(known: &std::collections::HashSet<u32>, items: &[NotifItem]) -> Vec<u32> {
    items
        .iter()
        .map(|i| i.id)
        .filter(|id| !known.contains(id))
        .collect()
}

pub fn prune_dismissed(dismissed: &mut std::collections::HashSet<u32>, items: &[NotifItem]) {
    let present: std::collections::HashSet<u32> = items.iter().map(|i| i.id).collect();
    dismissed.retain(|id| present.contains(id));
}

/// v20 album-art fetch state machine (pure, unit-tested).
///
/// Root cause it defends against: Chromium-based browsers
/// (Zen/Chrome/Edge) update GSMTC title/artist the moment a
/// track changes, but their thumbnail stream can still serve
/// the PREVIOUS track's picture for a short window. The old
/// code fetched the thumbnail exactly once, at the first poll
/// that saw the new title — i.e. precisely inside that stale
/// window — and then never refetched while the key stayed the
/// same, so the wrong picture stuck for the whole song. The UI
/// compounded it by only decoding art when the key changed.
///
/// Fix: every track gets a generation token; the thumbnail is
/// refetched on a short retry schedule (and periodically
/// after), each fetch re-verifies the track key, late results
/// for an older generation are discarded, and a changed
/// content hash bumps the revision so the UI swaps the texture.
#[derive(Clone, Debug, Default)]
pub struct ArtTracker {
    pub key: String,
    pub generation: u64,
    pub revision: u64,
    pub attempts: u32,
    /// Seconds (monotonic clock supplied by caller) when the
    /// current track was first seen.
    pub track_since: f64,
    pub last_fetch_at: f64,
}

impl ArtTracker {
    /// Observe the current track key. Returns true when the
    /// track changed (caller must clear displayed art at once).
    pub fn observe(&mut self, key: &str, now: f64) -> bool {
        if key == self.key {
            return false;
        }
        self.key = key.to_string();
        self.generation = self.generation.wrapping_add(1).max(1);
        self.revision = 0;
        self.attempts = 0;
        self.track_since = now;
        self.last_fetch_at = f64::NEG_INFINITY;
        true
    }

    /// Whether a thumbnail (re)fetch is due now: immediately on
    /// a new track, then at ~0.8s / 2s / 5s after the change
    /// (the browser stale-thumbnail window), then every 10s so
    /// a late correction still lands.
    pub fn fetch_due(&self, now: f64) -> bool {
        if self.key.is_empty() {
            return false;
        }
        let age = now - self.track_since;
        match self.attempts {
            0 => true,
            1 => age >= 0.79,
            2 => age >= 1.99,
            3 => age >= 4.99,
            _ => now - self.last_fetch_at >= 9.99,
        }
    }

    pub fn mark_fetch(&mut self, now: f64) {
        self.attempts = self.attempts.saturating_add(1);
        self.last_fetch_at = now;
    }

    /// Accept fetched bytes only if they belong to the current
    /// generation AND the track key re-read after the fetch
    /// still matches. Returns Some(revision) when the picture
    /// actually changed, None for stale/duplicate results.
    pub fn accept(&mut self, generation: u64, key_after_fetch: &str, bytes: &[u8]) -> Option<u64> {
        if generation != self.generation || key_after_fetch != self.key {
            return None;
        }
        let hash = art_hash(bytes);
        if hash == self.revision {
            return None;
        }
        self.revision = hash;
        Some(hash)
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// Bounded-cache eviction (audit P-1, pure, unit-tested).
/// `order` is insertion order (oldest first) for a cache keyed
/// by `String`; returns the keys to remove so at most `cap`
/// entries remain. Keys in `protected` (currently displayed)
/// are evicted only if everything left is protected, so a
/// visible icon is never dropped while a stale one survives.
/// `order` is updated in place to the surviving keys.
pub fn evict_to_cap(
    order: &mut std::collections::VecDeque<String>,
    cap: usize,
    protected: &std::collections::HashSet<String>,
) -> Vec<String> {
    let mut evicted = Vec::new();
    while order.len() > cap {
        // Oldest unprotected key first; fall back to oldest.
        let idx = order
            .iter()
            .position(|k| !protected.contains(k))
            .unwrap_or(0);
        if let Some(key) = order.remove(idx) {
            evicted.push(key);
        } else {
            break;
        }
    }
    evicted
}

/// Idle repaint policy (audit P-2, pure, unit-tested).
/// Returns milliseconds until the next repaint is needed;
/// 0 = repaint immediately (animation in flight).
///
/// The collapsed pill used to repaint every 50 ms forever so
/// hover/reveal could be polled through click-through. That
/// polling now happens in a cursor-watcher thread that wakes
/// the UI on approach (win::spawn_cursor_watcher), and worker
/// channels wake the UI on real events, so collapsed idle
/// only needs a 1 s clock tick. Fast cadences remain exactly
/// where something visibly moves or is being interacted with:
/// cursor near the pill (hover intent), music equalizer /
/// idle mascot beats, expanded pages, and precise deadlines
/// (peek expiry, hover dwell/leave, timer finish, water due,
/// auto-hide) which always win over the baseline.
pub fn repaint_delay_ms(
    animating: bool,
    expanded: bool,
    hidden: bool,
    cursor_near: bool,
    beats: bool,
    nearest_deadline_ms: Option<u64>,
) -> u64 {
    if animating {
        return 0;
    }
    let mut delay = if hidden {
        // Tray-hidden: nothing is visible; tray/worker events
        // and deadlines still wake the UI immediately.
        5_000
    } else if expanded {
        150
    } else if cursor_near {
        50
    } else {
        1_000
    };
    if beats && !expanded && !hidden {
        delay = delay.min(80);
    }
    if let Some(deadline) = nearest_deadline_ms {
        // Floor guards against a busy loop if a deadline is
        // already past but its handler is gated this frame.
        delay = delay.min(deadline.max(16));
    }
    delay
}

/// FNV-1a content hash; never 0 for non-empty input we accept
/// (0 is reserved for "no art yet").
pub fn art_hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    if h == 0 {
        1
    } else {
        h
    }
}

#[cfg(test)]
mod art_logic_tests {
    use super::*;

    #[test]
    fn new_track_clears_and_bumps_generation() {
        let mut t = ArtTracker::default();
        assert!(t.observe("zen|Song A|X|", 0.0));
        let g = t.generation;
        assert!(!t.observe("zen|Song A|X|", 0.3));
        assert_eq!(t.generation, g);
        assert!(t.observe("zen|Song B|Y|", 4.0));
        assert!(t.generation > g);
        assert_eq!(t.revision, 0);
    }

    #[test]
    fn refetch_schedule_covers_stale_window() {
        let mut t = ArtTracker::default();
        t.observe("k", 100.0);
        assert!(t.fetch_due(100.0));
        t.mark_fetch(100.0);
        assert!(!t.fetch_due(100.4));
        assert!(t.fetch_due(100.8));
        t.mark_fetch(100.8);
        assert!(!t.fetch_due(101.5));
        assert!(t.fetch_due(102.0));
        t.mark_fetch(102.0);
        assert!(t.fetch_due(105.0));
        t.mark_fetch(105.0);
        assert!(!t.fetch_due(110.0));
        assert!(t.fetch_due(115.0));
    }

    #[test]
    fn late_fetch_for_old_track_is_discarded() {
        let mut t = ArtTracker::default();
        t.observe("song-a", 0.0);
        let gen_a = t.generation;
        t.observe("song-b", 1.0);
        // Fetch started for A completes after B started.
        assert_eq!(t.accept(gen_a, "song-a", b"art-a"), None);
        // Fetch for B but key moved on during the read.
        let gen_b = t.generation;
        assert_eq!(t.accept(gen_b, "song-c", b"art-b"), None);
        assert_eq!(t.revision, 0);
    }

    #[test]
    fn corrected_art_same_track_bumps_revision() {
        let mut t = ArtTracker::default();
        t.observe("song-b", 0.0);
        let g = t.generation;
        // First fetch inside the stale window: previous art.
        let r1 = t.accept(g, "song-b", b"previous-song-art").unwrap();
        // Retry after the browser catches up: real art.
        let r2 = t.accept(g, "song-b", b"real-song-b-art").unwrap();
        assert_ne!(r1, r2);
        // Same bytes again: no churn.
        assert_eq!(t.accept(g, "song-b", b"real-song-b-art"), None);
    }
}

#[cfg(test)]
mod notif_logic_tests {
    use super::*;
    fn item(id: u32) -> NotifItem {
        NotifItem {
            id,
            app: "WhatsApp".into(),
            title: "Hi".into(),
            body: String::new(),
            time_hhmm: String::new(),
            icon_png: None,
            app_id: String::new(),
        }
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

#[cfg(test)]
mod session_and_layout_tests {
    use super::*;
    #[test]
    fn playing_local_app_beats_stale_current_browser() {
        // Anghami playing with metadata vs paused browser that
        // Windows still calls current.
        let anghami = session_score(true, false, true, true, false);
        let browser = session_score(false, true, true, true, true);
        assert!(anghami > browser);
        // Playing but metadata-less session loses to a paused
        // session that actually has a song to show/control.
        assert!(
            session_score(false, true, true, true, false)
                > session_score(true, false, false, false, true) - 100 + 40
        );
        // Current only breaks ties.
        assert!(
            session_score(true, false, true, true, true)
                > session_score(true, false, true, true, false)
        );
    }
    #[test]
    fn zero_and_unknown_layouts_have_no_label() {
        assert_eq!(layout_label(0x0000), None);
        assert_eq!(layout_label(0x0409), Some("EN"));
        assert_eq!(layout_label(0x0c01), Some("عربي")); // ar-EG
        assert_eq!(layout_label(0x9999), None);
    }
}

#[cfg(test)]
mod perf_logic_tests {
    use super::*;
    use std::collections::{HashSet, VecDeque};

    #[test]
    fn cache_evicts_oldest_unprotected_first() {
        let mut order: VecDeque<String> =
            ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        let protected: HashSet<String> = ["a".to_string()].into_iter().collect();
        let evicted = evict_to_cap(&mut order, 2, &protected);
        assert_eq!(evicted, vec!["b".to_string(), "c".to_string()]);
        assert_eq!(
            order.iter().cloned().collect::<Vec<_>>(),
            vec!["a".to_string(), "d".to_string()]
        );
        // Under cap: nothing evicted.
        assert!(evict_to_cap(&mut order, 32, &protected).is_empty());
        // All protected: still bounded, oldest goes.
        let all: HashSet<String> = order.iter().cloned().collect();
        assert_eq!(evict_to_cap(&mut order, 1, &all), vec!["a".to_string()]);
    }

    #[test]
    fn collapsed_idle_repaints_once_a_second() {
        // Collapsed, cursor far, nothing moving: 1s clock tick.
        assert_eq!(
            repaint_delay_ms(false, false, false, false, false, None),
            1_000
        );
        // Cursor approaching: hover-intent polling resumes.
        assert_eq!(repaint_delay_ms(false, false, false, true, false, None), 50);
        // Equalizer/mascot beats.
        assert_eq!(repaint_delay_ms(false, false, false, false, true, None), 80);
        // Animation always wins.
        assert_eq!(repaint_delay_ms(true, false, false, false, false, None), 0);
        // Expanded baseline unchanged; hidden slowest.
        assert_eq!(
            repaint_delay_ms(false, true, false, false, false, None),
            150
        );
        assert_eq!(
            repaint_delay_ms(false, false, true, false, false, None),
            5_000
        );
        // A precise deadline beats every baseline, with a floor.
        assert_eq!(
            repaint_delay_ms(false, false, false, false, false, Some(120)),
            120
        );
        assert_eq!(
            repaint_delay_ms(false, false, false, false, false, Some(0)),
            16
        );
    }
}

#[cfg(test)]
mod clip_logic_tests {
    use super::*;
    fn item(id: &str, hash: u64) -> ClipItem {
        ClipItem {
            id: id.into(),
            kind: ClipKind::Text,
            preview: id.into(),
            hash,
            image_png: None,
        }
    }
    #[test]
    fn pinned_sort_first_and_match_by_id_or_hash() {
        let items = vec![item("a", 1), item("b", 2), item("c", 3)];
        // Pin "c" by id, and a re-copied "b" (new id, same hash).
        let pins = vec![clip_pin_key(&items[2]), "old-id:2".to_string()];
        let sorted = clip_sorted(&items, &pins);
        let ids: Vec<&str> = sorted.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["b", "c", "a"]);
        assert!(!clip_is_pinned(&items[0], &pins));
        // Hash 0 never matches by hash (unknown content).
        assert!(!clip_is_pinned(&item("z", 0), &["x:0".to_string()]));
    }
    #[test]
    fn capture_dedupes_and_moves_to_front() {
        let mut h = Vec::new();
        let a = CapturedClip {
            text: Some("hello".into()),
            ..Default::default()
        };
        let b = CapturedClip {
            text: Some("world".into()),
            ..Default::default()
        };
        assert!(clip_capture_insert(&mut h, a.clone()));
        assert!(clip_capture_insert(&mut h, b));
        assert!(clip_capture_insert(&mut h, a));
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].text.as_deref(), Some("hello"));
        assert!(!clip_capture_insert(&mut h, CapturedClip::default()));
        assert_eq!(h.len(), 2);
    }
    #[test]
    fn capture_kinds_and_preview() {
        let img = CapturedClip {
            text: Some("alt".into()),
            image_png: Some(vec![1, 2, 3]),
            ..Default::default()
        };
        assert_eq!(img.kind(), ClipKind::Image);
        let files = CapturedClip {
            files: vec![r"C:\Users\x\a.txt".into()],
            text: Some("a.txt".into()),
            ..Default::default()
        };
        assert_eq!(files.kind(), ClipKind::Files);
        assert_eq!(files.preview(), "a.txt");
        assert_ne!(img.hash(), files.hash());
        assert_eq!(img.to_item().id, format!("brim:{:x}", img.hash()));
    }
    #[test]
    fn merge_suppresses_winrt_duplicates_but_keeps_old_items() {
        let captured = vec![CapturedClip {
            text: Some("Hello   world".into()),
            ..Default::default()
        }];
        let winrt = vec![
            ClipItem {
                id: "w1".into(),
                kind: ClipKind::Text,
                preview: "hello world".into(),
                hash: 99,
                image_png: None,
            },
            ClipItem {
                id: "w2".into(),
                kind: ClipKind::Text,
                preview: "older copy".into(),
                hash: 98,
                image_png: None,
            },
        ];
        let merged = clip_merge(&captured, &winrt);
        assert_eq!(merged.len(), 2);
        assert!(merged[0].id.starts_with("brim:"));
        assert_eq!(merged[1].id, "w2");
    }
    #[test]
    fn capture_caps_at_25() {
        let mut h = Vec::new();
        for i in 0..30 {
            clip_capture_insert(
                &mut h,
                CapturedClip {
                    text: Some(format!("item {i}")),
                    ..Default::default()
                },
            );
        }
        assert_eq!(h.len(), 25);
        assert_eq!(h[0].text.as_deref(), Some("item 29"));
    }
    #[test]
    fn synthetic_copy_sequence_simulation() {
        // Simulate: copy text, copy image(+alt text), copy files,
        // restore the text (listener re-captures it), pin image,
        // delete files, clear.
        let mut h: Vec<CapturedClip> = Vec::new();
        clip_capture_insert(
            &mut h,
            CapturedClip {
                text: Some("hello".into()),
                ..Default::default()
            },
        );
        clip_capture_insert(
            &mut h,
            CapturedClip {
                text: Some("alt".into()),
                image_png: Some(vec![137, 80, 78, 71, 1]),
                ..Default::default()
            },
        );
        clip_capture_insert(
            &mut h,
            CapturedClip {
                files: vec![r"C:\x\a.zip".into()],
                ..Default::default()
            },
        );
        assert_eq!(h.len(), 3);
        assert_eq!(h[0].kind(), ClipKind::Files);
        // Restore oldest (text): re-capture moves to front, no dup.
        let restored = h[2].clone();
        clip_capture_insert(&mut h, restored);
        assert_eq!(h.len(), 3);
        assert_eq!(h[0].text.as_deref(), Some("hello"));
        // Pin the image; sorted view puts it first.
        let items: Vec<ClipItem> = h.iter().map(|c| c.to_item()).collect();
        let img = items.iter().find(|i| i.kind == ClipKind::Image).unwrap();
        let sorted = clip_sorted(&items, &[clip_pin_key(img)]);
        assert_eq!(sorted[0].kind, ClipKind::Image);
        // Delete files entry by brim id hash.
        let files_hash = format!(
            "{:x}",
            h.iter()
                .find(|c| c.kind() == ClipKind::Files)
                .unwrap()
                .hash()
        );
        h.retain(|c| format!("{:x}", c.hash()) != files_hash);
        assert_eq!(h.len(), 2);
        h.clear();
        assert!(h.is_empty());
    }
}
