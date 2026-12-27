//! GSMTC media sessions: ranking, commands, album-art thumbnail fetch.
#![allow(unused_imports)]
#[cfg(windows)]
use super::common::*;
use crate::state::*;
use std::sync::mpsc::{Receiver, Sender};
#[cfg(windows)]
use std::time::Duration;
#[cfg(windows)]
use windows::core::*;
#[cfg(windows)]
use windows::Win32::Foundation::*;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::*;

/// state::session_score). No AUMID dedupe: one app can own
/// several sessions (browser windows, Electron players like
/// Anghami) and the playing one is not always the first.
/// Display, art and commands all use this same order, so
/// what you see is what the buttons control.
fn ordered_sessions(
    manager: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager,
) -> Vec<windows::Media::Control::GlobalSystemMediaTransportControlsSession> {
    use windows::Media::Control::*;
    let current_id = manager
        .GetCurrentSession()
        .and_then(|s| s.SourceAppUserModelId())
        .map(|s| s.to_string())
        .unwrap_or_default();
    let mut scored: Vec<(i32, usize, GlobalSystemMediaTransportControlsSession)> = Vec::new();
    if let Ok(list) = manager.GetSessions() {
        for (i, sess) in list.into_iter().take(10).enumerate() {
            let status = sess
                .GetPlaybackInfo()
                .and_then(|info| info.PlaybackStatus())
                .ok();
            let playing =
                status == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
            let paused =
                status == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused);
            let has_timeline = sess
                .GetTimelineProperties()
                .map(|t| {
                    let end = t.EndTime().map(|v| v.Duration).unwrap_or(0);
                    let start = t.StartTime().map(|v| v.Duration).unwrap_or(0);
                    end > start
                })
                .unwrap_or(false);
            // Metadata check only when it can change the
            // ranking (playing/paused sessions).
            let has_metadata = if playing || paused {
                sess.TryGetMediaPropertiesAsync()
                    .and_then(|o| o.get())
                    .map(|props| {
                        !props
                            .Title()
                            .map(|v| v.to_string())
                            .unwrap_or_default()
                            .trim()
                            .is_empty()
                            || !props
                                .Artist()
                                .map(|v| v.to_string())
                                .unwrap_or_default()
                                .trim()
                                .is_empty()
                    })
                    .unwrap_or(false)
            } else {
                false
            };
            let is_current = !current_id.is_empty()
                && sess
                    .SourceAppUserModelId()
                    .map(|v| v.to_string())
                    .unwrap_or_default()
                    == current_id;
            let score = session_score(playing, paused, has_metadata, has_timeline, is_current);
            scored.push((score, i, sess));
        }
    }
    // Highest score first; original order breaks ties.
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, sess)| sess).collect()
}

// ---------- Media (any app) ----------
pub fn spawn_media(tx: Sender<MediaState>, rx: Receiver<MediaCmd>) {
    std::thread::spawn(move || {
        ro_init_mta();
        use windows::Media::Control::*;
        let manager = match GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .and_then(|op| op.get())
        {
            Ok(m) => m,
            Err(_) => return,
        };
        let snapshot = |manager: &GlobalSystemMediaTransportControlsSessionManager| {
            let mut title = String::new();
            let mut pos = 0.0f64;
            if let Some(s) = ordered_sessions(manager).into_iter().next() {
                if let Ok(props) = s.TryGetMediaPropertiesAsync().and_then(|o| o.get()) {
                    title = props.Title().map(|v| v.to_string()).unwrap_or_default();
                }
                if let Ok(tl) = s.GetTimelineProperties() {
                    let p = tl
                        .Position()
                        .map(|v| v.Duration as f64 / 1e7)
                        .unwrap_or(0.0);
                    let st = tl
                        .StartTime()
                        .map(|v| v.Duration as f64 / 1e7)
                        .unwrap_or(0.0);
                    pos = p - st;
                }
            }
            (title, pos)
        };
        let changed = |before: &(String, f64), after: &(String, f64)| {
            after.0 != before.0 || after.1 < before.1 - 1.0 || after.1 > before.1 + 2.5
        };
        // v20: generation-token art tracker with a refetch
        // schedule (see state::ArtTracker). The old code
        // fetched art once at the first poll seeing the new
        // title — exactly when Chromium browsers still serve
        // the previous track's thumbnail — and never again.
        let mut art = ArtTracker::default();
        let mut last_thumb: Option<Vec<u8>> = None;
        let clock = std::time::Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(cmd) => {
                    // v20: order sessions playing-first (current
                    // session first among equals) so commands
                    // and display target the same session even
                    // when a paused app lingers in the list.
                    let sessions = ordered_sessions(&manager);
                    match cmd {
                        MediaCmd::Next | MediaCmd::Previous => {
                            let before = snapshot(&manager);
                            let mut done = false;
                            for session in &sessions {
                                let ok = match cmd {
                                    MediaCmd::Next => session
                                        .TrySkipNextAsync()
                                        .and_then(|o| o.get())
                                        .unwrap_or(false),
                                    _ => session
                                        .TrySkipPreviousAsync()
                                        .and_then(|o| o.get())
                                        .unwrap_or(false),
                                };
                                if ok {
                                    std::thread::sleep(Duration::from_millis(350));
                                    if changed(&before, &snapshot(&manager)) {
                                        done = true;
                                        break;
                                    }
                                }
                            }
                            if !done {
                                send_media_key(match cmd {
                                    MediaCmd::Next => 0xB0,
                                    _ => 0xB1,
                                });
                                std::thread::sleep(Duration::from_millis(350));
                                done = changed(&before, &snapshot(&manager));
                            }
                            if !done {
                                send_appcommand(match cmd {
                                    MediaCmd::Next => 11,
                                    _ => 12,
                                });
                            }
                        }
                        MediaCmd::PlayPause | MediaCmd::Seek(_) => {
                            let mut done = false;
                            for session in &sessions {
                                if done {
                                    break;
                                }
                                done = match cmd {
                                    MediaCmd::PlayPause => session
                                        .GetPlaybackInfo()
                                        .and_then(|i| i.PlaybackStatus())
                                        .map(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
                                        .and_then(|playing| {
                                            if playing { session.TryPauseAsync()?.get() }
                                            else { session.TryPlayAsync()?.get() }
                                        })
                                        .unwrap_or(false),
                                    MediaCmd::Seek(secs) => {
                                        let start = session.GetTimelineProperties()
                                            .and_then(|t| t.StartTime())
                                            .map(|t| t.Duration).unwrap_or(0);
                                        let mut target = start + (secs * 10_000_000.0) as i64;
                                        if let Ok(tl) = session.GetTimelineProperties() {
                                            if let Ok(min) = tl.MinSeekTime() { target = target.max(min.Duration); }
                                            if let Ok(max) = tl.MaxSeekTime() {
                                                if max.Duration > 0 { target = target.min(max.Duration); }
                                            }
                                        }
                                        session.TryChangePlaybackPositionAsync(target)
                                            .and_then(|o| o.get()).unwrap_or(false)
                                    }
                                    _ => unreachable!(),
                                };
                            }
                        }
                    }
                    // v14: fall through to an immediate state
                    // poll. The old `continue` starved state
                    // updates during drag-seek commands, so
                    // the bar/times froze then jumped.
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                Err(_) => {}
            }
            let mut st = MediaState::default();
            // v20 session selection: prefer a PLAYING session
            // (the current one if it is playing); fall back to
            // the current session, then any session. Display,
            // art and controls must all come from this one
            // session — mixing a paused app's session with the
            // playing app's is how title/art can disagree.
            let session = ordered_sessions(&manager).into_iter().next();
            if let Some(session) = session {
                st.has_session = true;
                let raw_id = session
                    .SourceAppUserModelId()
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                st.source_app = friendly_app(&raw_id);
                // Playing state first: timeline Position is the
                // position AS OF LastUpdatedTime, and browsers
                // update it rarely — using it raw made the seek
                // bar lag the song by tens of seconds (user
                // 28 Dec: song at 1:00, bar at 0:30). Age it by
                // wall-clock time since LastUpdatedTime.
                if let Ok(info) = session.GetPlaybackInfo() {
                    st.seek_enabled = info
                        .Controls()
                        .and_then(|c| c.IsPlaybackPositionEnabled())
                        .unwrap_or(false);
                    if let Ok(s) = info.PlaybackStatus() {
                        st.playing =
                            s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
                    }
                }
                if let Ok(timeline) = session.GetTimelineProperties() {
                    let mut pos = timeline
                        .Position()
                        .map(|t| t.Duration as f64 / 1e7)
                        .unwrap_or(0.0);
                    if st.playing {
                        if let Ok(updated) = timeline.LastUpdatedTime() {
                            // DateTime.UniversalTime: 100ns ticks
                            // since 1601-01-01 UTC.
                            let now_ticks = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| {
                                    (d.as_secs() + 11_644_473_600) * 10_000_000
                                        + u64::from(d.subsec_nanos()) / 100
                                })
                                .unwrap_or(0) as i64;
                            let age = (now_ticks - updated.UniversalTime) as f64 / 1e7;
                            if (0.0..=3600.0).contains(&age) {
                                pos += age;
                            }
                        }
                    }
                    let end = timeline
                        .EndTime()
                        .map(|t| t.Duration as f64 / 1e7)
                        .unwrap_or(0.0);
                    let start = timeline
                        .StartTime()
                        .map(|t| t.Duration as f64 / 1e7)
                        .unwrap_or(0.0);
                    if end > start {
                        st.duration_secs = end - start;
                        st.position_secs = (pos - start).clamp(0.0, st.duration_secs);
                    }
                }
                if let Ok(props) = session.TryGetMediaPropertiesAsync().and_then(|o| o.get()) {
                    st.title = props.Title().map(|s| s.to_string()).unwrap_or_default();
                    st.artist = props.Artist().map(|s| s.to_string()).unwrap_or_default();
                    let album = props
                        .AlbumTitle()
                        .map(|v| v.to_string())
                        .unwrap_or_default();
                    st.album = album.clone();
                    // Raw AUMID in the key (not the friendly
                    // name): two browser profiles/apps that map
                    // to the same friendly name must not share
                    // a track identity.
                    let key = format!("{}|{}|{}|{}", raw_id, st.title, st.artist, album);
                    let now = clock.elapsed().as_secs_f64();
                    if art.observe(&key, now) {
                        last_thumb = None;
                    }
                    if art.fetch_due(now) {
                        let generation = art.generation;
                        art.mark_fetch(now);
                        let fetched = props
                            .Thumbnail()
                            .ok()
                            .and_then(|t| read_thumbnail(&t))
                            .filter(|bytes| image::load_from_memory(bytes).is_ok());
                        if let Some(bytes) = fetched {
                            // Re-read properties AFTER the fetch:
                            // if the track moved on while the
                            // stream was reading, discard.
                            let key_after = session
                                .TryGetMediaPropertiesAsync()
                                .and_then(|o| o.get())
                                .map(|p| {
                                    format!(
                                        "{}|{}|{}|{}",
                                        raw_id,
                                        p.Title().map(|s| s.to_string()).unwrap_or_default(),
                                        p.Artist().map(|s| s.to_string()).unwrap_or_default(),
                                        p.AlbumTitle().map(|v| v.to_string()).unwrap_or_default()
                                    )
                                })
                                .unwrap_or_default();
                            if art.accept(generation, &key_after, &bytes).is_some() {
                                last_thumb = Some(bytes);
                            }
                        }
                    }
                    st.thumbnail_key = art.key.clone();
                    st.thumbnail_generation = art.generation;
                    st.thumbnail_revision = art.revision;
                    st.thumbnail_png = if art.revision != 0 {
                        last_thumb.clone()
                    } else {
                        None
                    };
                }
            } else {
                art.clear();
                last_thumb = None;
            }
            if tx.send(st).is_err() {
                return;
            }
        }
    });
}

fn send_media_key(vk: u16) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VIRTUAL_KEY,
    };
    unsafe {
        let scan = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16;
        let make = |flags: KEYBD_EVENT_FLAGS| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let inputs = [
            make(KEYEVENTF_EXTENDEDKEY),
            make(KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
        ];
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn send_appcommand(command: isize) {
    use windows::core::w;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetForegroundWindow, PostMessageW, WM_APPCOMMAND,
    };
    unsafe {
        let lparam = LPARAM(command << 16);
        let fg = GetForegroundWindow();
        if !fg.is_invalid() {
            let _ = PostMessageW(Some(fg), WM_APPCOMMAND, WPARAM(fg.0 as usize), lparam);
        }
        if let Ok(tray) = FindWindowW(w!("Shell_TrayWnd"), None) {
            let _ = PostMessageW(Some(tray), WM_APPCOMMAND, WPARAM(tray.0 as usize), lparam);
        }
    }
}

fn friendly_app(id: &str) -> String {
    let lower = id.to_lowercase();
    for (needle, name) in [
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("firefox", "Firefox"),
        ("spotify", "Spotify"),
        ("zen", "Zen"),
        ("brave", "Brave"),
        ("vlc", "VLC"),
    ] {
        if lower.contains(needle) {
            return name.to_string();
        }
    }
    let base = id.split('!').next().unwrap_or(id);
    let base = base.split('_').next().unwrap_or(base);
    base.rsplit('.').next().unwrap_or(base).to_string()
}
