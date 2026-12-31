use crate::config::Config;
use crate::icons;
use crate::pages::{self, timer::TimerState, water::WaterState, Page};
use crate::state::*;
use crate::theme;
use crate::win;
use eframe::egui;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

mod animation;
mod peeks;
mod pill;
use animation::Spring;
use peeks::Peek;
use pill::{draw_pill, shoulder_w};

pub struct NotchApp {
    cfg: Config,
    page: Page,
    page_changed_at: Instant,
    w: Spring,
    h: Spring,
    radius: Spring,
    content_alpha: Spring,
    hover_since: Option<Instant>,
    leave_since: Option<Instant>,
    expanded: bool,
    force_open_until: Option<Instant>,
    hidden: bool,
    peek: Option<(Peek, Instant)>,
    media: MediaState,
    media_rx: Receiver<MediaState>,
    media_cmd: Sender<MediaCmd>,
    thumb_tex: Option<egui::TextureHandle>,
    thumb_key: String,
    thumb_generation: u64,
    thumb_revision: u64,
    /// v21 dominant album colour for the Glass tint gradient.
    art_tint: Option<egui::Color32>,
    notifs: NotifState,
    notif_rx: Receiver<NotifState>,
    notif_cmd: Sender<NotifCmd>,
    known_notif_ids: HashSet<u32>,
    notifs_primed: bool,
    devices: Vec<DeviceItem>,
    devices_rx: Receiver<Vec<DeviceItem>>,
    devices_cmd: Sender<DeviceCmd>,
    devices_fast: bool,
    dismissed_notif_ids: HashSet<u32>,
    /// Notchi fade delay: new content starts appearing 30ms
    /// (grow) / 50ms (shrink) after the outline starts moving.
    content_fade_at: Option<Instant>,
    prev_content_target: f32,
    sys_rx: Receiver<SysEvent>,
    tray_rx: Receiver<TrayCmd>,
    notif_icon_tex: HashMap<String, egui::TextureHandle>,
    /// Insertion order for the bounded notification-icon
    /// cache (audit P-1: was unbounded per app name).
    notif_icon_order: VecDeque<String>,
    water: WaterState,
    timer: TimerState,
    shelf: pages::shelf::ShelfState,
    clip: ClipState,
    clip_rx: Receiver<ClipState>,
    clip_cmd: Sender<ClipCmd>,
    clip_page: pages::clipboard::ClipPageState,
    notes: pages::notes::NotesState,
    cam: CameraState,
    cam_rx: Receiver<CameraState>,
    cam_cmd: Sender<CameraCmd>,
    cam_page: pages::camera::CameraPageState,
    /// Camera worker Start sent (page open); Stop on leave/
    /// collapse/disable so camera is never on in background.
    cam_active: bool,
    /// Last show_clipboard value sent to the worker; None
    /// forces the first frame to apply the saved config
    /// (disabled page = worker does no background work).
    clip_enabled_sent: Option<bool>,
    /// Right-click retract: suppress top-edge reveal until the
    /// mouse leaves the top zone, so it does not bounce back.
    retract_suppress: bool,
    manual_retract: bool,
    /// Pen/magnifier screen tool was up last frame: notch
    /// retracts fully while it is, restores when it closes
    /// (1 Jan 2027 user request).
    tool_was_active: bool,
    mascot_tex: Option<egui::TextureHandle>,
    /// v19 user idle GIF (frames + timing), reloaded when
    /// cfg.idle_gif_version changes; idle_since drives playback.
    idle_gif: Option<crate::idle_gif::IdleGif>,
    idle_gif_loaded_version: Option<u64>,
    idle_since: Option<Instant>,
    mic_in_use: bool,
    taskbar_hidden: bool,
    /// Current pill rect inside the fixed window (points).
    /// Hover/click-through are computed against this, never by
    /// resizing the OS window (v9 animation architecture).
    pill_rect: egui::Rect,
    /// Animated nav-button widths (fit-content active pill).
    nav_widths: HashMap<Page, f32>,
    /// Auto-hide (Notchi-style): 1.0 = fully slid down/visible,
    /// 0.0 = retracted into the top edge leaving a 3px sliver.
    slide: Spring,
    revealed: bool,
    last_activity: Instant,
    /// Main window HWND (Windows), for click-through toggling.
    hwnd_raw: isize,
    /// Last system-poll gates sent to win::set_system_gates
    /// (volume, battery); sentinel (true, true) = defaults,
    /// so the first frame applies the saved config.
    sys_gates: (bool, bool),
    /// Display-change generation last re-centered for
    /// (audit W-1/W-2; Windows only, inert elsewhere).
    display_gen_handled: u64,
    /// Fallback display-metrics check (in case a change
    /// delivered no message and the watcher missed it).
    last_display_check: Instant,
    display_sig: (i32, i32, i32),
}

/// Wake-on-event channel forwarder (audit P-2). Worker
/// threads send on mpsc channels the UI only drains during a
/// repaint; without a wake, collapsed idle would have to
/// repaint at poll cadence just to notice peeks. A forwarder
/// thread per channel blocks on recv (zero CPU idle),
/// forwards, and requests a repaint — but only when the
/// message's signature changed, so periodic identical
/// snapshots (notification fallback poll ~1.2s, devices
/// background poll 15s) do not wake the UI. `None` signature
/// means always wake (rare, user-visible events). Media is
/// deliberately NOT forwarded: that thread sends a snapshot
/// every 250ms unconditionally, which would defeat idle
/// entirely; collapsed music state refreshes on the 1s tick
/// and beats cadence instead.
fn wake_on<T, S>(
    rx: Receiver<T>,
    ctx: egui::Context,
    signature: impl Fn(&T) -> Option<S> + Send + 'static,
) -> Receiver<T>
where
    T: Send + 'static,
    S: PartialEq + Send + 'static,
{
    let (tx, out_rx) = channel();
    std::thread::spawn(move || {
        let mut last: Option<S> = None;
        while let Ok(msg) = rx.recv() {
            let sig = signature(&msg);
            let wake = match &sig {
                None => true,
                Some(s) => last.as_ref() != Some(s),
            };
            if sig.is_some() {
                last = sig;
            }
            if tx.send(msg).is_err() {
                return;
            }
            if wake {
                ctx.request_repaint();
            }
        }
    });
    out_rx
}

impl NotchApp {
    pub fn new(ctx: egui::Context) -> Self {
        let mut cfg = Config::load();
        cfg.start_with_windows = win::start_with_windows_enabled();
        let (media_tx, media_rx) = channel();
        let (media_cmd, media_cmd_rx) = channel();
        win::spawn_media(media_tx, media_cmd_rx);
        let (notif_tx, notif_rx) = channel();
        let (notif_cmd, notif_cmd_rx) = channel();
        win::spawn_notifications(notif_tx, notif_cmd_rx);
        let notif_rx = wake_on(notif_rx, ctx.clone(), |n: &NotifState| {
            // Signature over everything the UI shows; the
            // fallback poll re-sends identical state ~1.2s.
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            n.access_allowed.hash(&mut h);
            n.access_checked.hash(&mut h);
            n.diagnostic.hash(&mut h);
            for i in &n.items {
                i.id.hash(&mut h);
                i.app.hash(&mut h);
                i.title.hash(&mut h);
                i.body.hash(&mut h);
            }
            Some(h.finish())
        });
        let (clip_tx, clip_rx) = channel();
        let (clip_cmd, clip_cmd_rx) = channel();
        win::spawn_clipboard(clip_tx, clip_cmd_rx);
        let clip_rx = wake_on(clip_rx, ctx.clone(), |c: &ClipState| {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            c.loaded.hash(&mut h);
            c.history_enabled.hash(&mut h);
            c.diagnostic.hash(&mut h);
            for i in &c.items {
                i.id.hash(&mut h);
                i.hash.hash(&mut h);
            }
            Some(h.finish())
        });
        let (cam_tx, cam_rx) = channel();
        let (cam_cmd, cam_cmd_rx) = channel();
        win::spawn_camera(cam_tx, cam_cmd_rx);
        let cam_rx = wake_on(cam_rx, ctx.clone(), |_| None::<()>);
        let (devices_tx, devices_rx) = channel();
        let (devices_cmd, devices_cmd_rx) = channel();
        win::spawn_devices(devices_tx, devices_cmd_rx);
        let devices_rx = wake_on(devices_rx, ctx.clone(), |d: &Vec<DeviceItem>| {
            Some(
                d.iter()
                    .map(|i| (i.name.clone(), i.kind.clone(), i.battery))
                    .collect::<Vec<_>>(),
            )
        });
        let (sys_tx, sys_rx) = channel();
        win::spawn_system(sys_tx);
        let sys_rx = wake_on(sys_rx, ctx.clone(), |_| None::<()>);
        let (tray_tx, tray_rx) = channel();
        win::spawn_tray(tray_tx);
        let tray_rx = wake_on(tray_rx, ctx, |_| None::<()>);
        let water = WaterState::new(&cfg);
        let timer = TimerState::new(&cfg);
        Self {
            cfg,
            page: Page::Music,
            page_changed_at: Instant::now(),
            w: Spring::new(theme::COLLAPSED_W),
            h: Spring::new(theme::COLLAPSED_H),
            radius: Spring::new(theme::RADIUS_COLLAPSED),
            content_alpha: Spring::new(0.0),
            hover_since: None,
            leave_since: None,
            expanded: false,
            force_open_until: None,
            hidden: false,
            peek: None,
            media: MediaState::default(),
            media_rx,
            media_cmd,
            thumb_tex: None,
            thumb_key: String::new(),
            thumb_generation: 0,
            thumb_revision: 0,
            art_tint: None,
            notifs: NotifState::default(),
            notif_rx,
            notif_cmd,
            known_notif_ids: HashSet::new(),
            notifs_primed: false,
            devices: Vec::new(),
            devices_rx,
            devices_cmd,
            devices_fast: false,
            dismissed_notif_ids: HashSet::new(),
            content_fade_at: None,
            prev_content_target: 0.0,
            sys_rx,
            tray_rx,
            notif_icon_tex: HashMap::new(),
            notif_icon_order: VecDeque::new(),
            water,
            timer,
            shelf: pages::shelf::ShelfState::default(),
            clip: ClipState::default(),
            clip_rx,
            clip_cmd,
            clip_page: pages::clipboard::ClipPageState::default(),
            notes: pages::notes::NotesState::default(),
            cam: CameraState::default(),
            cam_rx,
            cam_cmd,
            cam_page: pages::camera::CameraPageState::default(),
            cam_active: false,
            clip_enabled_sent: None,
            retract_suppress: false,
            manual_retract: false,
            tool_was_active: false,
            mascot_tex: None,
            idle_gif: None,
            idle_gif_loaded_version: None,
            idle_since: None,
            mic_in_use: false,
            taskbar_hidden: false,
            pill_rect: egui::Rect::from_min_size(
                egui::pos2((theme::WIN_W - theme::COLLAPSED_W) / 2.0, 0.0),
                egui::vec2(theme::COLLAPSED_W, theme::COLLAPSED_H),
            ),
            nav_widths: HashMap::new(),
            slide: Spring::new(1.0),
            revealed: true,
            last_activity: Instant::now(),
            hwnd_raw: 0,
            sys_gates: (true, true),
            display_gen_handled: 0,
            last_display_check: Instant::now(),
            display_sig: (
                win::screen_width(),
                win::screen_height(),
                (win::dpi_scale() * 1000.0) as i32,
            ),
        }
    }

    fn accent(&self) -> egui::Color32 {
        theme::set_style(&self.cfg.style);
        // v19: a user-picked accent wins over the style accent,
        // on every style; untouched installs keep style accents.
        if self.cfg.accent_explicit {
            let a = self.cfg.accent;
            egui::Color32::from_rgb(a[0], a[1], a[2])
        } else {
            theme::style_accent()
        }
    }

    fn visible_pages(&self) -> Vec<Page> {
        let mut v = Vec::new();
        if self.cfg.show_music {
            v.push(Page::Music);
        }
        if self.cfg.show_notifications {
            v.push(Page::Notifications);
        }
        if self.cfg.show_devices {
            v.push(Page::Devices);
        }
        if self.cfg.show_pen {
            v.push(Page::Pen);
        }
        if self.cfg.show_timer {
            v.push(Page::Timer);
        }
        if self.cfg.show_water {
            v.push(Page::Water);
        }
        if self.cfg.show_shortcuts {
            v.push(Page::Shortcuts);
        }
        if self.cfg.show_shelf {
            v.push(Page::Shelf);
        }
        if self.cfg.show_clipboard {
            v.push(Page::Clipboard);
        }
        if self.cfg.show_notes {
            v.push(Page::Notes);
        }
        if self.cfg.show_camera {
            v.push(Page::Camera);
        }
        v.push(Page::Settings);
        v
    }

    /// Disabled page = fully gone (user request 27 Dec): no
    /// peek/reminder/HUD from a page turned off in Settings.
    /// System HUDs with no page (brightness, caps/num lock,
    /// keyboard language, mic) keep their own toggles.
    fn peek_allowed(&self, peek: &Peek) -> bool {
        match peek {
            Peek::Notification { .. } => self.cfg.show_notifications,
            Peek::Volume { .. } => self.cfg.show_music,
            Peek::Battery { .. } => self.cfg.show_devices && self.cfg.battery_peek,
            Peek::Water => self.cfg.show_water && self.cfg.water_enabled,
            Peek::Timer { .. } => self.cfg.show_timer,
            Peek::Note { .. } => self.cfg.show_notes,
            Peek::Brightness { .. } | Peek::Text { .. } => true,
        }
    }

    fn set_peek(&mut self, peek: Peek, secs: f32) {
        if self.hidden || !self.peek_allowed(&peek) {
            return;
        }
        self.peek = Some((peek, Instant::now() + Duration::from_secs_f32(secs)));
    }

    fn drain_channels(&mut self, ctx: &egui::Context) {
        // Coalesce snapshot channels to the latest message:
        // media sends every 250ms, so at idle cadence several
        // snapshots queue up; only the newest can be shown,
        // and decoding/checking the stale ones is wasted work.
        let mut latest_media = None;
        while let Ok(m) = self.media_rx.try_recv() {
            latest_media = Some(m);
        }
        if let Some(mut m) = latest_media {
            m.received_at = Some(Instant::now());
            // v20 art sync: track identity is (key, generation);
            // picture identity adds the content revision. On a
            // track change clear old art immediately. When the
            // media thread later delivers a CORRECTED picture
            // for the same track (browser thumbnail lag), the
            // revision changes and the texture is replaced —
            // the old key-only check ignored that correction,
            // so the previous song's art stuck all song long.
            if m.thumbnail_key != self.thumb_key || m.thumbnail_generation != self.thumb_generation
            {
                self.thumb_key = m.thumbnail_key.clone();
                self.thumb_generation = m.thumbnail_generation;
                self.thumb_revision = 0;
                self.thumb_tex = None;
            }
            if m.thumbnail_revision != self.thumb_revision {
                if self.cfg.show_music {
                    self.thumb_revision = m.thumbnail_revision;
                    self.art_tint = m.thumbnail_png.as_ref().and_then(|b| dominant_color(b));
                    self.thumb_tex = m
                        .thumbnail_png
                        .as_ref()
                        .and_then(|bytes| decode_texture_square(ctx, bytes, "media-thumb"));
                } else {
                    // Music page disabled (audit R-4): no art
                    // decode/tint work. Revision stays 0 so
                    // re-enabling decodes the current art on
                    // the next snapshot instead of showing a
                    // cleared texture until the track changes.
                    self.thumb_revision = 0;
                    self.thumb_tex = None;
                    self.art_tint = None;
                }
            }
            if m.thumbnail_revision == 0 {
                self.art_tint = None;
            }
            // The texture is decoded; retaining the PNG bytes
            // in state only duplicates memory (audit P-1).
            // The media thread re-sends bytes with each
            // snapshot, so nothing needs the stored copy.
            m.thumbnail_png = None;
            self.media = m;
        }
        let mut latest_notifs = None;
        while let Ok(n) = self.notif_rx.try_recv() {
            latest_notifs = Some(n);
        }
        if let Some(mut n) = latest_notifs {
            // Suppress ids dismissed in the notch whose removal a
            // poll already in flight has not seen yet. v14: prune
            // dismissed ids once a poll no longer contains them —
            // the set was never cleared, so if Windows ever reused
            // an id, that notification was suppressed forever
            // (no peek, no list entry, no bell).
            prune_dismissed(&mut self.dismissed_notif_ids, &n.items);
            n.items
                .retain(|i| !self.dismissed_notif_ids.contains(&i.id));
            // Decode app logos FIRST, so a fresh notification's peek
            // already has the real icon (e.g. WhatsApp) in its peek.
            // Skipped entirely while the page is disabled
            // (audit R-4); known/primed tracking below still
            // runs so re-enabling never peeks stale items.
            if self.cfg.show_notifications {
                for item in &n.items {
                    if !self.notif_icon_tex.contains_key(&item.app) {
                        if let Some(bytes) = &item.icon_png {
                            if let Some(tex) = decode_texture(ctx, bytes, "notif-app-icon", 128) {
                                self.notif_icon_tex.insert(item.app.clone(), tex);
                                self.notif_icon_order.push_back(item.app.clone());
                            }
                        }
                    }
                }
                // Bound the icon cache (audit P-1): at most 32
                // app textures, evicting oldest apps not in
                // the current list first. An evicted app still
                // in the list re-decodes on the next poll,
                // which re-sends its icon bytes.
                let protected: HashSet<String> = n.items.iter().map(|i| i.app.clone()).collect();
                for key in evict_to_cap(&mut self.notif_icon_order, 32, &protected) {
                    self.notif_icon_tex.remove(&key);
                }
            }
            // Icon bytes are decoded (or page disabled); do
            // not retain a PNG copy per stored notification.
            for item in &mut n.items {
                item.icon_png = None;
            }
            if self.notifs_primed {
                let fresh_ids = fresh_notif_ids(&self.known_notif_ids, &n.items);
                let fresh: Vec<_> = n
                    .items
                    .iter()
                    .filter(|i| fresh_ids.contains(&i.id))
                    .collect();
                if let Some(first) = fresh.first() {
                    let secs = self.cfg.notification_peek_secs;
                    // v17: peek mirrors the card — icon + title +
                    // small preview, no app-name text.
                    let (title, body) = if first.title.is_empty() {
                        (first.body.clone(), String::new())
                    } else {
                        (first.title.clone(), first.body.clone())
                    };
                    let (title, body) = if self.cfg.private_notifications {
                        ("New notification".to_string(), String::new())
                    } else {
                        (title, body)
                    };
                    self.set_peek(
                        Peek::Notification {
                            app: first.app.clone(),
                            title,
                            body,
                            app_id: first.app_id.clone(),
                        },
                        secs,
                    );
                }
            }
            self.known_notif_ids = n.items.iter().map(|i| i.id).collect();
            self.notifs_primed = true;
            self.notifs = n;
        }
        while let Ok(d) = self.devices_rx.try_recv() {
            self.devices = d;
        }
        // Latest snapshot only (like media/notifications):
        // assigning every queued ClipState drops the previous
        // one's image bytes each time; if the worker ever
        // publishes in a burst the UI must not chew through
        // stale snapshots on the hover frame.
        let mut latest_clip = None;
        while let Ok(c) = self.clip_rx.try_recv() {
            latest_clip = Some(c);
        }
        if let Some(c) = latest_clip {
            self.clip = c;
        }
        let mut latest_cam = None;
        while let Ok(c) = self.cam_rx.try_recv() {
            latest_cam = Some(c);
        }
        if let Some(c) = latest_cam {
            self.cam = c;
        }
        // (Assignment in the loop already keeps only the
        // latest device snapshot.)
        while let Ok(ev) = self.sys_rx.try_recv() {
            match ev {
                SysEvent::Volume { level, muted } => {
                    self.set_peek(Peek::Volume { level, muted }, 1.5)
                }
                SysEvent::Brightness { level } => self.set_peek(Peek::Brightness { level }, 1.5),
                SysEvent::CapsLock(on) => self.set_peek(
                    Peek::Text {
                        icon: icons::KEYBOARD,
                        text: format!("Caps Lock {}", if on { "On" } else { "Off" }),
                    },
                    1.2,
                ),
                SysEvent::NumLock(on) => self.set_peek(
                    Peek::Text {
                        icon: icons::KEYBOARD,
                        text: format!("Num Lock {}", if on { "On" } else { "Off" }),
                    },
                    1.2,
                ),
                SysEvent::Layout(name) => self.set_peek(
                    Peek::Text {
                        icon: icons::GLOBE,
                        text: name,
                    },
                    1.2,
                ),
                SysEvent::Battery {
                    percent,
                    charging,
                    low,
                } => {
                    if self.cfg.battery_peek {
                        self.set_peek(
                            Peek::Battery {
                                percent,
                                charging,
                                low,
                            },
                            2.5,
                        );
                    }
                }
                SysEvent::MicInUse(on) => {
                    self.mic_in_use = on;
                    if self.cfg.mic_indicator {
                        self.set_peek(
                            Peek::Text {
                                icon: icons::MIC,
                                text: if on {
                                    "Mic in use".into()
                                } else {
                                    "Mic off".into()
                                },
                            },
                            1.2,
                        );
                    }
                }
            }
        }
        while let Ok(cmd) = self.tray_rx.try_recv() {
            match cmd {
                TrayCmd::Open => {
                    self.hidden = false;
                    self.revealed = true;
                    self.manual_retract = false;
                    self.last_activity = Instant::now();
                    self.force_open_until = Some(Instant::now() + Duration::from_secs(6));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                }
                TrayCmd::OpenSettings => {
                    self.hidden = false;
                    self.revealed = true;
                    self.last_activity = Instant::now();
                    self.page = Page::Settings;
                    self.page_changed_at = Instant::now();
                    self.force_open_until = Some(Instant::now() + Duration::from_secs(6));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                }
                TrayCmd::ToggleVisible => {
                    self.hidden = !self.hidden;
                    if !self.hidden {
                        self.revealed = true;
                        self.last_activity = Instant::now();
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(!self.hidden));
                }
                TrayCmd::Quit => {
                    // Explicit shutdown flush (audit R-5):
                    // persist before closing, not only in
                    // on_exit, so Quit is safe even if the
                    // close path changes.
                    self.cfg.flush();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if self.cfg.show_water && self.cfg.water_enabled {
            if Instant::now() >= self.water.next_due && !matches!(self.peek, Some((Peek::Water, _)))
            {
                self.set_peek(Peek::Water, 60.0);
            }
        } else {
            // Page/reminder off: keep pushing the due time out
            // so re-enabling starts a fresh interval instead of
            // an instant reminder.
            self.water.reset(&self.cfg);
        }
    }

    /// Hover = global cursor over the current pill rect (points,
    /// inside the fixed window). egui pointer position alone is
    /// not enough: with click-through outside the pill, egui
    /// stops seeing the mouse the moment it leaves the pill.
    fn cursor_local(&self, ctx: &egui::Context) -> Option<egui::Pos2> {
        let (cx, cy) = win::cursor_pos()?;
        let outer = ctx.input(|i| i.viewport().outer_rect)?;
        let ppp = ctx.pixels_per_point();
        Some(egui::pos2(
            cx as f32 / ppp - outer.min.x,
            cy as f32 / ppp - outer.min.y,
        ))
    }

    fn cursor_inside(&self, ctx: &egui::Context) -> bool {
        let Some(local) = self.cursor_local(ctx) else {
            return ctx.input(|i| i.pointer.hover_pos().is_some());
        };
        if local.y < 0.0 {
            return false;
        }
        if self.pill_rect.contains(local) {
            return true;
        }
        // v13 shoulders are part of the pill: hover/click area
        // includes the concave shoulder zones at the top corners.
        let s = shoulder_w(self.radius.x);
        local.y <= self.pill_rect.min.y + s
            && local.x >= self.pill_rect.min.x - s
            && local.x <= self.pill_rect.max.x + s
    }
}

/// Album art: center-crop pixels to a SQUARE before upload, so
/// the texture itself is square and fills the art box edge to
/// edge. v8 relied on UV crop + fit_to_exact_size, but egui's
/// Image keeps maintain_aspect_ratio=true by default, so a 16:9
/// thumbnail was letterboxed inside the 64x64 box (user photo).
/// v21 dominant album colour: average of saturated pixels,
/// darkened toward the glass tint. None for gray/empty art.
fn dominant_color(bytes: &[u8]) -> Option<egui::Color32> {
    let img = image::load_from_memory(bytes).ok()?.to_rgb8();
    let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
    for px in img.pixels().step_by(37) {
        let (pr, pg, pb) = (px[0] as i32, px[1] as i32, px[2] as i32);
        let sat = pr.max(pg).max(pb) - pr.min(pg).min(pb);
        if sat > 28 {
            r += px[0] as u64;
            g += px[1] as u64;
            b += px[2] as u64;
            n += 1;
        }
    }
    if n < 8 {
        return None;
    }
    Some(egui::Color32::from_rgb(
        (r / n) as u8,
        (g / n) as u8,
        (b / n) as u8,
    ))
}

fn decode_texture_square(
    ctx: &egui::Context,
    bytes: &[u8],
    name: &str,
) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let side = img.width().min(img.height());
    let x = (img.width() - side) / 2;
    let y = (img.height() - side) / 2;
    let cropped = image::imageops::crop_imm(&img, x, y, side, side).to_image();
    // Bound texture memory (audit P-1): album art can arrive
    // at 1000px+ but is displayed at ~64pt; 256px covers
    // 200% DPI with headroom and caps one texture at 256KB.
    let cropped = if side > 256 {
        image::imageops::thumbnail(&cropped, 256, 256)
    } else {
        cropped
    };
    let size = [cropped.width() as usize, cropped.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, cropped.as_raw());
    Some(ctx.load_texture(name, color, egui::TextureOptions::LINEAR))
}

/// Decode with a maximum dimension bound (audit P-1):
/// notification logos display at 36pt, the mascot at 22pt;
/// oversized sources are thumbnailed instead of uploading a
/// full-size texture per app.
fn decode_texture(
    ctx: &egui::Context,
    bytes: &[u8],
    name: &str,
    max_dim: u32,
) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let img = if img.width() > max_dim || img.height() > max_dim {
        image::imageops::thumbnail(&img, max_dim, max_dim)
    } else {
        img
    };
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture(name, color, egui::TextureOptions::LINEAR))
}

impl eframe::App for NotchApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    /// Explicit shutdown (audit R-5): flush config on every
    /// exit path (tray Quit also flushes before Close).
    /// Worker threads are process-lifetime by design and die
    /// with the process; tray-icon/overlay teardown lives in
    /// their own modules.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.cfg.flush();
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Frame watchdog (31 Dec 2026 hang): log any frame
        // that blocks the UI thread >250ms, so a future
        // "not responding" has a timestamped culprit window
        // in the log instead of guesswork.
        struct FrameWatch(Instant);
        impl Drop for FrameWatch {
            fn drop(&mut self) {
                let ms = self.0.elapsed().as_millis();
                if ms > 250 {
                    crate::log::warn(&format!("slow UI frame: {ms}ms"));
                }
            }
        }
        let _frame_watch = FrameWatch(Instant::now());
        // Background only: no taskbar button / Alt-Tab entry.
        // Window starts hidden; apply WS_EX_TOOLWINDOW before the
        // first show, then re-check every frame so winit show/
        // resize/focus can never resurrect the button (v5 bug).
        #[cfg(windows)]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(handle) = frame.window_handle() {
                if let RawWindowHandle::Win32(h) = handle.as_raw() {
                    if h.hwnd.get() != self.hwnd_raw {
                        self.hwnd_raw = h.hwnd.get();
                        win::install_hit_test(h.hwnd.get());
                        // v16: DWM backdrop disabled for ALL styles — on our
                        // layered click-through window it washed the whole
                        // fixed window gray (user screenshot). Acrylic/Glass
                        // are solid frosted palettes now. Once per HWND is
                        // enough; it never turns back on.
                        win::set_acrylic(h.hwnd.get(), false);
                        // Cursor/display watcher: wakes the UI on
                        // approach or display change so collapsed
                        // idle can sleep between 1s clock ticks.
                        win::spawn_cursor_watcher(h.hwnd.get(), ctx.clone());
                    }
                    let ok = win::hide_from_taskbar(h.hwnd.get());
                    if ok && !self.taskbar_hidden {
                        self.taskbar_hidden = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    }
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = frame;
            if !self.taskbar_hidden {
                self.taskbar_hidden = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            }
        }
        self.drain_channels(ctx);
        if self.cfg.show_shelf && ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            self.page = Page::Shelf;
            self.force_open_until = Some(Instant::now() + Duration::from_secs(2));
        }
        // Disabled-page work gates (audit R-4): mirror config
        // into the system poller (volume/battery), and free
        // textures whose page is off. Re-enabling re-decodes
        // from the next worker snapshot (<=1.2s notifications,
        // <=250ms media), so nothing stale is shown.
        let gates = (
            self.cfg.show_music,
            self.cfg.show_devices && self.cfg.battery_peek,
        );
        if gates != self.sys_gates {
            self.sys_gates = gates;
            #[cfg(windows)]
            win::set_system_gates(gates.0, gates.1);
        }
        if !self.cfg.show_music && (self.thumb_tex.is_some() || self.thumb_revision != 0) {
            self.thumb_tex = None;
            self.thumb_revision = 0;
            self.art_tint = None;
        }
        if self.clip_enabled_sent != Some(self.cfg.show_clipboard) {
            self.clip_enabled_sent = Some(self.cfg.show_clipboard);
            let _ = self
                .clip_cmd
                .send(ClipCmd::SetEnabled(self.cfg.show_clipboard));
            if !self.cfg.show_clipboard {
                self.clip = ClipState::default();
            }
        }
        if !self.cfg.show_notifications && !self.notif_icon_tex.is_empty() {
            self.notif_icon_tex.clear();
            self.notif_icon_order.clear();
        }
        // Display/DPI robustness (audit W-1/W-2): re-center
        // on the primary display when the watcher/wndproc
        // reports a change, with a periodic metrics check as
        // fallback. Position only — winit owns DPI resizing,
        // and the pill/click-through geometry is recomputed
        // from pixels_per_point every frame.
        #[cfg(windows)]
        {
            let gen = win::display_generation();
            if gen != self.display_gen_handled {
                self.display_gen_handled = gen;
                if self.hwnd_raw != 0 && win::recenter_top(self.hwnd_raw) {
                    crate::log::info("display changed; window re-centered");
                }
                self.display_sig = (
                    win::screen_width(),
                    win::screen_height(),
                    (win::dpi_scale() * 1000.0) as i32,
                );
                self.last_display_check = Instant::now();
            }
        }
        if self.last_display_check.elapsed() >= Duration::from_secs(2) {
            self.last_display_check = Instant::now();
            let sig = (
                win::screen_width(),
                win::screen_height(),
                (win::dpi_scale() * 1000.0) as i32,
            );
            if sig != self.display_sig {
                self.display_sig = sig;
                #[cfg(windows)]
                if self.hwnd_raw != 0 && win::recenter_top(self.hwnd_raw) {
                    crate::log::info("display metrics changed; window re-centered");
                }
            }
        }
        // Disabled Timer page: stop any running countdown/
        // stopwatch so nothing can peek, beep or sit in the pill.
        if !self.cfg.show_timer && self.timer.any_running() {
            self.timer.stop_all();
        }
        // A peek whose page was just disabled disappears now.
        if let Some((peek, _)) = &self.peek {
            if !self.peek_allowed(peek) {
                self.peek = None;
            }
        }
        // Timer finish: peek (Arabic, shaped in peek_ui) + beep.
        if let Some(finished) = if self.cfg.show_timer {
            self.timer.tick(&self.cfg)
        } else {
            None
        } {
            use crate::pages::timer::TimerFinished;
            let text = match finished {
                TimerFinished::Timer => "خلص الوقت",
                TimerFinished::FocusDone => "خلص وقت التركيز",
                TimerFinished::BreakDone => "خلصت الاستراحة",
            };
            if self.cfg.timer_sound {
                win::beep();
            }
            self.set_peek(
                Peek::Timer {
                    text: text.to_string(),
                },
                4.0,
            );
        }
        // Screen tool (pen/magnifier) gate: while drawing or
        // using the lens the notch retracts fully upward and
        // stays hidden; when the tool closes it comes back
        // as the normal collapsed pill (1 Jan 2027 request).
        let tool_active = crate::state::screen_tool_active();
        match crate::state::tool_transition(self.tool_was_active, tool_active) {
            crate::state::ToolTransition::HideNotch => {
                self.expanded = false;
                self.revealed = false;
                self.force_open_until = None;
                self.peek = None;
                self.hover_since = None;
            }
            crate::state::ToolTransition::RestoreNotch => {
                self.expanded = false;
                self.revealed = true;
                self.manual_retract = false;
                self.retract_suppress = false;
                self.hover_since = None;
                self.last_activity = Instant::now();
            }
            crate::state::ToolTransition::None => {}
        }
        self.tool_was_active = tool_active;
        if tool_active {
            // Nothing may reveal/expand/peek over the tool.
            self.expanded = false;
            self.revealed = false;
            self.force_open_until = None;
            self.peek = None;
        }
        // Quick Notes reminders: fire once (peek + beep),
        // only when Notes page enabled and no screen tool is
        // up; disabled page = no reminders fire at all.
        if self.cfg.show_notes && !tool_active && !self.hidden {
            let due = self.notes.take_due(crate::state::now_unix());
            if let Some((id, title)) = due.into_iter().next() {
                win::beep();
                self.set_peek(Peek::Note { id, title }, 8.0);
            }
        }
        // Note editor expands with the notch at the top:
        // keep the notch open while editing.
        // Camera runs ONLY while its page is open and the
        // notch expanded (privacy + performance); leaving,
        // collapsing, disabling, or a screen tool stops it
        // (worker finalizes any recording first).
        let cam_want = self.cfg.show_camera
            && self.page == Page::Camera
            && self.expanded
            && !tool_active
            && !self.hidden;
        if cam_want && !self.cam_active {
            self.cam_active = true;
            let _ = self.cam_cmd.send(CameraCmd::Start {
                folder: pages::camera::effective_folder(&self.cfg),
            });
        } else if !cam_want && self.cam_active {
            self.cam_active = false;
            let _ = self.cam_cmd.send(CameraCmd::Stop);
        }
        let editor_open = self.cfg.show_notes && self.notes.editor_open() && !tool_active;
        if editor_open {
            self.expanded = true;
            self.revealed = true;
            self.manual_retract = false;
            self.last_activity = Instant::now();
        }

        // Right-click anywhere on the notch (collapsed or
        // expanded) retracts it fully to the sliver, Notchi-style.
        // No context menu, no other action. Reveal is the usual
        // top-edge hover; suppress prevents an instant bounce-back
        // while the mouse is still over the shrinking pill/top edge.
        if !self.hidden
            && ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Secondary))
            && self.cursor_inside(ctx)
        {
            self.expanded = false;
            self.revealed = false;
            self.manual_retract = true;
            self.retract_suppress = true;
            self.peek = None;
            self.force_open_until = None;
            self.hover_since = None;
        }
        if self.retract_suppress {
            let clear = match self.cursor_local(ctx) {
                Some(local) => !self.cursor_inside(ctx) && local.y > 8.0,
                None => true,
            };
            if clear {
                self.retract_suppress = false;
            }
        }
        if self.mascot_tex.is_none() {
            self.mascot_tex = decode_texture(
                ctx,
                include_bytes!("../assets/mascot.png"),
                "tiny-mascot",
                128,
            );
        }
        if self.idle_gif_loaded_version != Some(self.cfg.idle_gif_version) {
            self.idle_gif_loaded_version = Some(self.cfg.idle_gif_version);
            self.idle_gif = crate::config::idle_gif_path(&self.cfg)
                .and_then(|path| std::fs::read(path).ok())
                .and_then(|bytes| crate::idle_gif::load_idle_gif(ctx, &bytes).ok());
        }
        if let Some((_, until)) = &self.peek {
            if Instant::now() >= *until {
                if matches!(self.peek, Some((Peek::Water, _))) {
                    self.water.snooze(5);
                }
                self.peek = None;
            }
        }
        if let Some(until) = self.force_open_until {
            if Instant::now() >= until {
                self.force_open_until = None;
            }
        }

        // Auto-hide reveal zone: mouse touching the top-center edge
        // (within the collapsed pill's x-range, y <= 3px) slides
        // the notch back down, Notchi-style.
        let ppp0 = ctx.pixels_per_point();
        if !self.hidden && !tool_active {
            if let Some((cx, cy)) = win::cursor_pos() {
                let screen_w = win::screen_width() as f32;
                let half = (theme::COLLAPSED_W / 2.0 + 24.0) * ppp0;
                if !self.retract_suppress
                    && (cy as f32) <= 3.0 * ppp0
                    && (cx as f32 - screen_w / 2.0).abs() <= half
                {
                    self.revealed = true;
                    self.manual_retract = false;
                    self.last_activity = Instant::now();
                }
            }
        }
        // Hover intent: 120 ms dwell to open, 350 ms outside to close.
        // Only counts once mostly slid down, so revealing does not
        // instantly expand.
        let hovering = !self.hidden
            && !tool_active
            && !self.retract_suppress
            && self.slide.x > 0.85
            && self.cursor_inside(ctx);
        if hovering {
            if self.hover_since.is_none() {
                self.hover_since = Some(Instant::now());
            }
            self.leave_since = None;
        } else {
            self.hover_since = None;
            if self.leave_since.is_none() {
                self.leave_since = Some(Instant::now());
            }
        }
        let dwell_done = self
            .hover_since
            .map(|t| t.elapsed() >= Duration::from_millis(120))
            .unwrap_or(false);
        let leave_done = self
            .leave_since
            .map(|t| t.elapsed() >= Duration::from_millis(350))
            .unwrap_or(false);
        if self.force_open_until.is_some() || (hovering && dwell_done) {
            self.expanded = true;
        } else if !hovering && leave_done {
            self.expanded = false;
        }

        // Auto-hide: any use (hover, expanded, peek, forced open)
        // keeps it down; idle past the delay retracts it upward.
        // Peeks therefore always show, then it retracts again.
        if hovering || self.expanded || self.peek.is_some() || self.force_open_until.is_some() {
            self.revealed = true;
            self.last_activity = Instant::now();
        } else if self.cfg.show_timer && self.timer.countdown_running() && !self.manual_retract {
            // A running countdown stays visible in the collapsed
            // pill (MM:SS) instead of auto-hiding away; a manual
            // right-click retract still wins until top-edge reveal.
            self.revealed = true;
            self.last_activity = Instant::now();
        } else if self.cfg.auto_hide
            && !self.hidden
            && self.last_activity.elapsed()
                >= Duration::from_secs_f32(self.cfg.auto_hide_delay_secs)
        {
            self.revealed = false;
        }
        if !self.cfg.auto_hide && !self.manual_retract && !tool_active {
            self.revealed = true;
        }
        if tool_active {
            self.revealed = false;
            self.expanded = false;
        }

        // Devices: poll fast + refresh immediately while the
        // Devices page is open, slow in background.
        let want_fast = self.expanded && self.page == Page::Devices && self.cfg.show_devices;
        if want_fast != self.devices_fast {
            self.devices_fast = want_fast;
            let _ = self.devices_cmd.send(DeviceCmd::SetFast(want_fast));
            if want_fast {
                let _ = self.devices_cmd.send(DeviceCmd::Refresh);
            }
        }

        // Target geometry for the current state.
        let peek_active = self.peek.is_some() && !self.expanded;
        // v9 correction: the expanded notch is ONE fixed size
        // for every page (Settings sliders). Fit-content applies
        // to the NAV BUTTON only (active pill hugs icon+label),
        // not to the page/notch — v8 misunderstood this.
        let (page_w, page_h) = (
            self.cfg.expanded_width.clamp(360.0, 560.0),
            self.cfg.expanded_height.clamp(200.0, 400.0),
        );
        let (target_w, target_h, target_r) = if self.expanded {
            (page_w, page_h, theme::RADIUS_EXPANDED)
        } else if peek_active {
            let hud = self.peek.as_ref().map(|(p, _)| p.is_hud()).unwrap_or(false);
            if hud {
                (theme::HUD_W, theme::HUD_H, 20.0)
            } else {
                (theme::PEEK_W, theme::PEEK_H, 19.0)
            }
        } else if hovering {
            // Hover lift: pill grows slightly before opening.
            (
                theme::COLLAPSED_W + 12.0,
                theme::COLLAPSED_H + 4.0,
                theme::RADIUS_COLLAPSED + 2.0,
            )
        } else {
            (
                theme::COLLAPSED_W,
                theme::COLLAPSED_H,
                theme::RADIUS_COLLAPSED,
            )
        };

        // Spring tuning copied from Notchi's island.rs (MIT):
        // grow width leads (420/30), height lags (300/26);
        // shrink near-critically damped (330/33, 420/38) so the
        // small pill never squashes below its size; radius
        // critically damped (420/41), corners never oscillate.
        // Direction decided by area, like Notchi's tune().
        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
        let growing = target_w * target_h > self.w.x * self.h.x;
        let ((kw, cw), (kh, ch)) = if growing {
            ((420.0, 30.0), (300.0, 26.0))
        } else {
            ((330.0, 33.0), (420.0, 38.0))
        };
        self.w.step(target_w, kw, cw, dt);
        self.h.step(target_h, kh, ch, dt);
        self.radius.step(target_r, 420.0, 41.0, dt);
        // Content opacity: Notchi's critically damped spring
        // (700/52.9, tau ~38ms) with fade-in delay after the
        // outline starts moving (30ms grow / 50ms shrink).
        let content_target = if self.expanded || peek_active {
            1.0
        } else {
            0.0
        };
        if content_target != self.prev_content_target {
            if content_target > 0.0 {
                let delay = if growing { 30 } else { 50 };
                self.content_fade_at = Some(Instant::now() + Duration::from_millis(delay));
            } else {
                self.content_fade_at = None;
            }
            self.prev_content_target = content_target;
        }
        let alpha_target = match self.content_fade_at {
            Some(t) if Instant::now() < t => 0.0,
            _ => content_target,
        };
        self.content_alpha.step(alpha_target, 700.0, 52.9, dt);
        // Slide spring for auto-hide retract/reveal: critically
        // damped retract (elegant rise into the edge), a touch
        // livelier reveal.
        let slide_target = if self.revealed { 1.0 } else { 0.0 };
        let (ks, cs) = if self.revealed {
            (260.0, 30.0)
        } else {
            (200.0, 26.0)
        };
        self.slide.step(slide_target, ks, cs, dt);
        let animating = !self.w.settled(target_w)
            || !self.h.settled(target_h)
            || !self.radius.settled(target_r)
            || (self.content_alpha.x - alpha_target).abs() > 0.002
            || self
                .content_fade_at
                .map(|t| Instant::now() < t)
                .unwrap_or(false)
            || !self.slide.settled(slide_target);

        // v9: animate ONLY the pill rect inside the fixed
        // window. No InnerSize/OuterPosition viewport commands,
        // ever — per-frame OS window resizing was the collapse
        // jank (compositor + DPI rounding every frame).
        let size = egui::vec2(self.w.x.max(60.0), self.h.x.max(24.0));
        // Retracted: pill sits above the screen leaving a 3px
        // sliver at the top edge to hover back onto.
        let pill_top = -(size.y - 3.0) * (1.0 - self.slide.x.clamp(0.0, 1.0));
        let pill_rect =
            egui::Rect::from_min_size(egui::pos2((theme::WIN_W - size.x) / 2.0, pill_top), size);
        self.pill_rect = pill_rect;
        // v10 click-through: WS_EX_TRANSPARENT toggled by the
        // global cursor poll + a pill-shaped window region.
        // Interactive only while the cursor is over the pill
        // (or mid-drag, so sliders don't lose the pointer);
        // everywhere else clicks reach the app below. v9's
        // HTTRANSPARENT subclass never forwarded clicks to
        // other apps, so the fixed window ate them all.
        {
            let ppp = ctx.pixels_per_point();
            // Editor panel (top-center, 540x372) joins the hit
            // rect while open so its fields receive clicks.
            let hit_rect = if editor_open {
                pill_rect.union(egui::Rect::from_min_size(
                    egui::pos2((theme::WIN_W - 540.0) / 2.0, 6.0),
                    egui::vec2(540.0, 372.0),
                ))
            } else {
                pill_rect
            };
            let l = (hit_rect.min.x * ppp).floor() as i32;
            let t = (hit_rect.min.y * ppp).floor() as i32;
            let r = (hit_rect.max.x * ppp).ceil() as i32;
            let b = (hit_rect.max.y * ppp).ceil() as i32;
            win::set_pill_hit_rect(l, t.max(0), r, b);
            let pointer_down = ctx.input(|i| i.pointer.any_down());
            let inside = pointer_down
                || self.cursor_inside(ctx)
                || (editor_open && self.cursor_local(ctx).is_some_and(|p| hit_rect.contains(p)));
            let shoulder = shoulder_w(self.radius.x); // v13 shoulders back, seamless
            win::update_click_through(
                self.hwnd_raw,
                inside,
                l,
                t,
                r,
                b,
                (self.radius.x * ppp).round() as i32,
                (shoulder * ppp).round() as i32,
            );
        }

        let accent = self.accent();
        let idle = win::idle_secs() >= self.cfg.mascot_idle_secs;
        let alpha = self.content_alpha.x.clamp(0.0, 1.0);
        let show_pages = self.expanded && alpha > 0.03;
        let show_peek = peek_active && alpha > 0.03;

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                // Fixed window: draw only the pill inside it.
                let rect = pill_rect;
                let r = self.radius.x.clamp(0.0, 40.0) as u8;
                let radius = egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: r,
                    se: r,
                };
                // v13: shoulders are back as ONE continuous filled
                // path (single mesh, same fill everywhere) with the
                // border only on the outer/bottom contour — no
                // stroke crosses the shoulder junction, so there
                // is no seam line (the v10 flaw). Flush top edge.
                let _ = radius;
                draw_pill(
                    ui.painter(),
                    rect,
                    r as f32,
                    shoulder_w(self.radius.x),
                    self.art_tint,
                );
                if show_pages || show_peek {
                    // Content fades in, dropping 6px into place.
                    let drop = (1.0 - alpha) * 6.0;
                    // Peeks lay out at their TARGET size, centered
                    // in the animating pill: content is revealed,
                    // never reflowed/squashed/clipped by the spring
                    // (v10: volume bar looked compressed, language
                    // text was cut). Padding is peek-specific —
                    // the page padding (16,12) left a 36px HUD
                    // only 12px of content height.
                    let inner = if show_peek {
                        egui::Rect::from_center_size(
                            rect.center() + egui::vec2(0.0, drop),
                            egui::vec2(target_w - 36.0, target_h - 16.0),
                        )
                    } else {
                        rect.shrink2(egui::vec2(theme::PAD, 16.0))
                            .translate(egui::vec2(0.0, drop))
                    };
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(inner)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    child.set_opacity(alpha);
                    child.set_clip_rect(if show_peek {
                        rect
                    } else {
                        inner.intersect(rect)
                    });
                    if show_pages {
                        self.pages_ui(&mut child, accent, ctx);
                    } else {
                        self.peek_ui(&mut child, accent);
                    }
                } else if alpha < 0.6 {
                    // Clock crossfades in as content fades out.
                    ui.set_opacity(1.0 - alpha);
                    self.collapsed_ui(ui, rect, accent, idle, ctx);
                    ui.set_opacity(1.0);
                }
            });

        if editor_open {
            pages::notes::editor_ui(ctx, &mut self.notes, accent);
        }

        // Idle repaint policy (audit P-2, see
        // state::repaint_delay_ms): collapsed idle sleeps to
        // a 1s clock tick. Hover/reveal approach wakes the UI
        // via the cursor watcher, worker events via channel
        // forwarders, and every time-based transition below
        // is scheduled at its exact deadline instead of being
        // discovered by 50ms polling.
        let now = Instant::now();
        let mut deadline_ms: Option<u64> = None;
        let mut consider = |at: Instant| {
            let ms = at.saturating_duration_since(now).as_millis() as u64;
            deadline_ms = Some(deadline_ms.map_or(ms, |d: u64| d.min(ms)));
        };
        if tool_active {
            // Poll for tool exit so the notch returns promptly.
            consider(now + Duration::from_millis(50));
        }
        if self.cfg.show_notes {
            if let Some(t) =
                crate::state::note_next_reminder(&self.notes.notes, crate::state::now_unix())
            {
                let secs = (t - crate::state::now_unix()).max(0) as u64;
                consider(now + Duration::from_secs(secs));
            }
        }
        if let Some((_, until)) = &self.peek {
            consider(*until);
        }
        if let Some(until) = self.force_open_until {
            consider(until);
        }
        if hovering && !self.expanded {
            if let Some(since) = self.hover_since {
                consider(since + Duration::from_millis(120));
            }
        }
        if !hovering && self.expanded {
            if let Some(since) = self.leave_since {
                consider(since + Duration::from_millis(350));
            }
        }
        if self.cfg.auto_hide
            && !self.hidden
            && self.revealed
            && !hovering
            && !self.expanded
            && self.peek.is_none()
            && self.force_open_until.is_none()
            && !self.manual_retract
            && !(self.cfg.show_timer && self.timer.countdown_running())
        {
            consider(self.last_activity + Duration::from_secs_f32(self.cfg.auto_hide_delay_secs));
        }
        if self.cfg.show_timer && self.timer.countdown_running() {
            // Finish beep/peek on time, not on the 1s tick.
            if let Some(left) = self.timer.remaining() {
                consider(now + left);
            }
        }
        // Not while hidden: the peek is suppressed then, so
        // next_due stays in the past and would pin repaint
        // at the deadline floor. Unhiding wakes via tray.
        if self.cfg.show_water
            && self.cfg.water_enabled
            && !self.hidden
            && !matches!(self.peek, Some((Peek::Water, _)))
        {
            consider(self.water.next_due);
        }
        // Cursor near the pill (or the top reveal strip):
        // keep the old 50ms hover polling, but only then.
        // The watcher zone is smaller than this margin, so
        // an approach wake always lands inside it.
        let cursor_near = !self.expanded
            && self
                .cursor_local(ctx)
                .map(|p| {
                    self.pill_rect.expand(64.0).contains(p)
                        || (p.y <= 8.0
                            && (p.x - theme::WIN_W / 2.0).abs() <= theme::COLLAPSED_W / 2.0 + 64.0)
                })
                .unwrap_or(false);
        let beats = !self.expanded
            && !peek_active
            && ((self.cfg.show_music && self.media.has_session && self.media.playing) || idle);
        let delay = repaint_delay_ms(
            animating || (self.expanded && self.cfg.show_music && self.media.playing),
            self.expanded,
            self.hidden,
            cursor_near,
            beats,
            deadline_ms,
        );
        if delay == 0 {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(delay));
        }
    }
}

impl NotchApp {
    fn collapsed_ui(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        accent: egui::Color32,
        idle: bool,
        ctx: &egui::Context,
    ) {
        let painter = ui.painter().clone();
        let center = rect.center();

        // Clock: 15pt semibold tabular, dead center, NO AM/PM
        // (v9). Vertically OPTICALLY centered: egui text anchors
        // center the line box, whose ascent/descent padding puts
        // the digits visibly off-center in a 30px pill. Instead
        // each glyph galley is placed so its visual mesh bounds
        // (the actual digit ink) center on the pill center,
        // using a digit's bounds as the shared baseline offset
        // so the colon stays on the same baseline.
        // v13: a running timer/pomodoro/stopwatch takes the pill
        // center (MM:SS, accent, timer icon at its left); the
        // clock returns when nothing runs.
        let timer_text = if self.cfg.show_timer {
            self.timer.pill_text()
        } else {
            None
        };
        let clock = timer_text
            .clone()
            .unwrap_or_else(|| win::clock_parts(&self.cfg.clock_format));
        let clock_color = if timer_text.is_some() {
            accent
        } else {
            theme::text()
        };
        let font = egui::FontId::new(15.0, crate::fonts::clock_family());
        let digit_galley = painter.layout_no_wrap("0".to_owned(), font.clone(), clock_color);
        let digit_w = digit_galley.size().x;
        let ink_center_y = digit_galley
            .rows
            .first()
            .map(|r| r.visuals.mesh_bounds.center().y)
            .unwrap_or(digit_galley.size().y / 2.0);
        let cells: Vec<(char, f32)> = clock
            .chars()
            .map(|c| {
                let w = if c == ':' {
                    painter
                        .layout_no_wrap(":".to_owned(), font.clone(), clock_color)
                        .size()
                        .x
                } else {
                    digit_w
                };
                (c, w)
            })
            .collect();
        let total_w: f32 = cells.iter().map(|(_, w)| w).sum();
        if timer_text.is_some() {
            icons::draw(
                &painter,
                egui::pos2(center.x - total_w / 2.0 - 13.0, center.y),
                icons::TIMER,
                15.0,
                accent,
            );
        }
        let mut x = center.x - total_w / 2.0;
        for (c, w) in cells {
            let galley = painter.layout_no_wrap(c.to_string(), font.clone(), clock_color);
            let gx = x + (w - galley.size().x) / 2.0;
            let gy = center.y - ink_center_y;
            painter.galley(egui::pos2(gx, gy), galley, clock_color);
            x += w;
        }

        // Left overlay: idle GIF (or default mascot) when
        // idle, else mic dot.
        if idle {
            if self.idle_since.is_none() {
                self.idle_since = Some(Instant::now());
            }
            let gif_tex = self
                .idle_gif
                .as_ref()
                .and_then(|g| g.frame_at(self.idle_since.map(|t| t.elapsed()).unwrap_or_default()));
            if let Some(tex) = gif_tex {
                let size = 24.0;
                let img_rect = egui::Rect::from_center_size(
                    egui::pos2(rect.min.x + 7.0 + size / 2.0, center.y),
                    egui::vec2(size, size),
                );
                ui.put(
                    img_rect,
                    egui::Image::new(tex)
                        .maintain_aspect_ratio(true)
                        .fit_to_exact_size(egui::vec2(size, size))
                        .corner_radius(8.0),
                );
                ctx.request_repaint_after(Duration::from_millis(50));
            } else if let Some(tex) = &self.mascot_tex {
                let t = ctx.input(|i| i.time) as f32;
                let bob = (t * 2.2).sin() * 1.5;
                let size = 22.0;
                let img_rect = egui::Rect::from_center_size(
                    egui::pos2(rect.min.x + 8.0 + size / 2.0, center.y + bob),
                    egui::vec2(size, size),
                );
                ui.put(
                    img_rect,
                    egui::Image::new(tex)
                        .maintain_aspect_ratio(false)
                        .fit_to_exact_size(egui::vec2(size, size))
                        .corner_radius(theme::RADIUS_SMALL + 1.0),
                );
            }
        } else if self.mic_in_use && self.cfg.mic_indicator {
            self.idle_since = None;
            painter.circle_filled(
                egui::pos2(rect.min.x + 16.0, center.y),
                4.0,
                theme::danger(),
            );
        }

        // Right overlay: equalizer while playing, else bell count.
        if self.cfg.show_music && self.media.has_session && self.media.playing {
            let t = ctx.input(|i| i.time) as f32;
            let bars = 5;
            let bar_w = 2.2;
            let gap = 2.0;
            let total = bars as f32 * bar_w + (bars - 1) as f32 * gap;
            let start_x = rect.max.x - 14.0 - total;
            for i in 0..bars {
                let phase = i as f32 * 1.37;
                let wave = ((t * 7.0 + phase).sin() * 0.5 + 0.5)
                    * ((t * 2.6 + phase * 2.1).sin() * 0.35 + 0.65);
                let h = 2.0 + wave * 12.0;
                let bx = start_x + i as f32 * (bar_w + gap);
                let bar = egui::Rect::from_center_size(
                    egui::pos2(bx + bar_w / 2.0, center.y),
                    egui::vec2(bar_w, h),
                );
                painter.rect_filled(bar, 1.1, accent);
            }
            ctx.request_repaint_after(Duration::from_millis(80));
        } else if self.cfg.show_notifications && !self.notifs.items.is_empty() {
            let count = self.notifs.items.len().to_string();
            let count_w = painter
                .layout_no_wrap(count.clone(), egui::FontId::proportional(11.5), accent)
                .size()
                .x;
            icons::draw(
                &painter,
                egui::pos2(rect.max.x - 14.0 - count_w - 7.0, center.y),
                icons::BELL,
                14.0,
                accent,
            );
            painter.text(
                egui::pos2(rect.max.x - 12.0, center.y),
                egui::Align2::RIGHT_CENTER,
                count,
                egui::FontId::proportional(11.5),
                accent,
            );
        }
    }

    fn peek_ui(&mut self, ui: &mut egui::Ui, accent: egui::Color32) {
        let Some((peek, _)) = &self.peek else { return };
        match peek {
            Peek::Notification {
                app,
                title,
                body,
                app_id,
            } => {
                // v16: click peek opens the app.
                let area = ui.max_rect();
                let resp = ui.interact(area, ui.id().with("peek-notif"), egui::Sense::click());
                let resp = theme::pointer(resp);
                if resp.clicked() {
                    let cmd = crate::state::NotifCmd::Open {
                        app_id: app_id.clone(),
                        app: app.clone(),
                    };
                    let _ = self.notif_cmd.send(cmd);
                }
                ui.horizontal_centered(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
                    if let Some(tex) = self.notif_icon_tex.get(app) {
                        ui.put(
                            rect,
                            egui::Image::new(tex)
                                .fit_to_exact_size(egui::vec2(36.0, 36.0))
                                .maintain_aspect_ratio(false)
                                .corner_radius(theme::RADIUS_SMALL + 1.0),
                        );
                    } else {
                        // Only if Windows gave no logo: initial letter
                        // in a tinted rounded square (same as cards).
                        ui.painter()
                            .rect_filled(rect, 11.0, accent.gamma_multiply(0.20));
                        let initial = app.chars().next().unwrap_or('?').to_uppercase().to_string();
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            initial,
                            egui::FontId::proportional(17.0),
                            accent,
                        );
                    }
                    ui.add_space(6.0);
                    let text_w = (ui.available_width() - 8.0).max(80.0);
                    ui.vertical(|ui| {
                        ui.set_width(text_w);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        // v17: no app name — icon, title, preview.
                        theme::one_line(
                            ui,
                            egui::RichText::new(crate::arabic::shape(&theme::preview_line(title)))
                                .size(13.0)
                                .strong()
                                .color(theme::text()),
                            text_w,
                        );
                        if !body.is_empty() {
                            theme::one_line(
                                ui,
                                egui::RichText::new(crate::arabic::shape(&theme::preview_line(
                                    body,
                                )))
                                .size(12.0)
                                .color(theme::text_dim()),
                                text_w,
                            );
                        }
                    });
                });
            }
            Peek::Volume { level, muted } => {
                bar_ui(
                    ui,
                    if *muted { icons::MUTE } else { icons::VOLUME },
                    *level,
                    if *muted {
                        "Muted".into()
                    } else {
                        format!("{}%", (level * 100.0).round() as i32)
                    },
                    accent,
                );
            }
            Peek::Brightness { level } => {
                bar_ui(
                    ui,
                    icons::BRIGHTNESS,
                    *level,
                    format!("{}%", (level * 100.0).round() as i32),
                    accent,
                );
            }
            Peek::Text { icon, text } => {
                ui.horizontal_centered(|ui| {
                    let shaped = crate::arabic::shape(text);
                    let text_w = ui
                        .painter()
                        .layout_no_wrap(
                            shaped.clone(),
                            egui::FontId::proportional(14.0),
                            theme::text(),
                        )
                        .size()
                        .x;
                    let total = 18.0 + 8.0 + text_w;
                    ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                    icons::ui_icon(ui, icon, 18.0, accent);
                    ui.add_space(2.0);
                    theme::label(
                        ui,
                        egui::RichText::new(shaped)
                            .size(14.0)
                            .strong()
                            .color(theme::text()),
                    );
                });
            }
            Peek::Battery {
                percent,
                charging,
                low,
            } => {
                let label = match (charging, percent) {
                    (true, Some(p)) => format!("Charging · {p}%"),
                    (true, None) => "Charging".into(),
                    (false, Some(p)) if *low => format!("Battery low · {p}%"),
                    (false, Some(p)) => format!("On battery · {p}%"),
                    (false, None) => "On battery".into(),
                };
                let color = if *low { theme::danger() } else { theme::text() };
                ui.horizontal_centered(|ui| {
                    let text_w = ui
                        .painter()
                        .layout_no_wrap(
                            label.clone(),
                            egui::FontId::proportional(14.0),
                            theme::text(),
                        )
                        .size()
                        .x;
                    let total = 20.0 + if *charging { 21.0 } else { 0.0 } + 8.0 + text_w;
                    ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                    icons::ui_icon(ui, icons::battery(*percent, *charging), 20.0, color);
                    if *charging {
                        icons::ui_icon(ui, icons::LIGHTNING, 15.0, accent);
                    }
                    theme::label(
                        ui,
                        egui::RichText::new(label).size(14.0).strong().color(color),
                    );
                });
            }
            Peek::Timer { text } => {
                ui.horizontal_centered(|ui| {
                    let shaped = crate::arabic::shape(text);
                    let text_w = ui
                        .painter()
                        .layout_no_wrap(
                            shaped.clone(),
                            egui::FontId::proportional(14.0),
                            theme::text(),
                        )
                        .size()
                        .x;
                    let total = 18.0 + 8.0 + text_w;
                    ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                    icons::ui_icon(ui, icons::TIMER, 18.0, accent);
                    ui.add_space(2.0);
                    theme::label(
                        ui,
                        egui::RichText::new(shaped)
                            .size(14.0)
                            .strong()
                            .color(theme::text()),
                    );
                });
            }
            Peek::Note { id, title } => {
                let id = *id;
                let title = title.clone();
                ui.horizontal_centered(|ui| {
                    icons::ui_icon(ui, icons::NOTE, 18.0, accent);
                    ui.add_space(2.0);
                    theme::label(
                        ui,
                        egui::RichText::new(crate::arabic::shape(&title))
                            .size(14.0)
                            .strong()
                            .color(theme::text()),
                    );
                    ui.add_space(8.0);
                    if theme::pointer(
                        ui.add(egui::Button::new("Snooze 10m").corner_radius(theme::RADIUS_MEDIUM)),
                    )
                    .clicked()
                    {
                        self.notes.snooze(id, 10);
                        self.peek = None;
                    }
                });
            }
            Peek::Water => {
                ui.horizontal_centered(|ui| {
                    ui.add_space(((ui.available_width() - 252.0) / 2.0).max(0.0));
                    icons::ui_icon(ui, icons::DROP, 22.0, accent);
                    theme::label(
                        ui,
                        egui::RichText::new("Drink water".to_string())
                            .size(17.0)
                            .strong()
                            .color(theme::text()),
                    );
                    ui.add_space(8.0);
                    if theme::pointer(
                        ui.add(
                            egui::Button::new(
                                egui::RichText::new("Drink".to_string())
                                    .color(egui::Color32::BLACK)
                                    .strong(),
                            )
                            .fill(accent)
                            .corner_radius(theme::RADIUS_MEDIUM),
                        ),
                    )
                    .clicked()
                    {
                        self.water.reset(&self.cfg);
                        self.peek = None;
                    }
                    if theme::pointer(
                        ui.add(egui::Button::new("Snooze 5m").corner_radius(theme::RADIUS_MEDIUM)),
                    )
                    .clicked()
                    {
                        self.water.snooze(5);
                        self.peek = None;
                    }
                });
            }
        }
    }

    fn pages_ui(&mut self, ui: &mut egui::Ui, accent: egui::Color32, ctx: &egui::Context) {
        let pages = self.visible_pages();
        if !pages.contains(&self.page) {
            self.page = pages[0];
        }
        let content_h = (ui.available_height() - theme::NAV_H).max(70.0);
        // Page transition: fade + slide up on switch.
        let t = (self.page_changed_at.elapsed().as_secs_f32() / 0.22).min(1.0);
        let ease_t = 1.0 - (1.0 - t).powi(3);
        if t < 1.0 {
            ctx.request_repaint();
        }
        let slide = (1.0 - ease_t) * 10.0;
        let content_rect = egui::Rect::from_min_size(
            ui.cursor().min + egui::vec2(0.0, slide),
            egui::vec2(ui.available_width(), content_h),
        );
        let mut content = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(content_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        content.set_opacity(ease_t);
        match self.page {
            Page::Music => {
                pages::music::ui(
                    &mut content,
                    &self.media,
                    self.thumb_tex.as_ref(),
                    &self.media_cmd,
                    accent,
                    self.art_tint,
                );
            }
            Page::Notifications => pages::notifications::ui(
                &mut content,
                &mut self.notifs,
                &self.notif_cmd,
                accent,
                &self.notif_icon_tex,
                &mut self.dismissed_notif_ids,
            ),
            Page::Devices => pages::devices::ui(&mut content, &self.devices, accent),
            Page::Pen => pages::pen::page_ui(&mut content, accent),
            Page::Timer => {
                if pages::timer::ui(&mut content, &mut self.cfg, &mut self.timer, accent) {
                    self.cfg.save();
                }
            }
            Page::Water => {
                if pages::water::ui(&mut content, &mut self.cfg, &mut self.water, accent) {
                    self.cfg.save();
                }
            }
            Page::Shortcuts => {
                if pages::shortcuts::ui(&mut content, &mut self.cfg, accent) {
                    self.cfg.save();
                }
            }
            Page::Shelf => pages::shelf::ui(&mut content, &mut self.shelf, accent),
            Page::Clipboard => pages::clipboard::ui(
                &mut content,
                &self.clip,
                &mut self.clip_page,
                &self.clip_cmd,
                accent,
            ),
            Page::Notes => pages::notes::ui(&mut content, &mut self.notes, accent),
            Page::Camera => pages::camera::ui(
                &mut content,
                &mut self.cam_page,
                &self.cam,
                &self.cfg,
                accent,
                &self.cam_cmd,
            ),
            Page::Settings => {
                if pages::settings::ui(&mut content, &mut self.cfg, accent) {
                    theme::set_style(&self.cfg.style);
                    self.cfg.save();
                }
            }
        }
        ui.add_space(content_h + 2.0);
        self.nav_ui(ui, &pages, accent);
    }

    /// Bottom icon-pill navigation. v9 fit-content: the ACTIVE
    /// button hugs its icon+label (measured, not a fixed 96px),
    /// inactive buttons are compact icon-only; widths spring
    /// between states on switch. The notch/page size itself is
    /// fixed — fit-content is the button, per user correction.
    fn nav_ui(&mut self, ui: &mut egui::Ui, pages: &[Page], accent: egui::Color32) {
        let dt = ui.ctx().input(|i| i.stable_dt).clamp(0.001, 0.05);
        // Measure fit-content target widths first.
        let mut targets: Vec<(Page, f32, f32)> = Vec::new(); // page, target, label_w
        for page in pages {
            let label_w = ui
                .painter()
                .layout_no_wrap(
                    page.label().to_owned(),
                    egui::FontId::proportional(12.5),
                    theme::text(),
                )
                .size()
                .x;
            // With 10 pages (Clipboard added) inactive pills
            // shrink a touch so the row still fits 440px.
            let inactive_w = if pages.len() > 11 {
                24.0
            } else if pages.len() > 10 {
                27.0
            } else if pages.len() > 9 {
                30.0
            } else {
                32.0
            };
            let target = if self.page == *page {
                // pad 12 + icon 17 + gap 6 + label + pad 12
                47.0 + label_w
            } else {
                inactive_w
            };
            targets.push((*page, target, label_w));
        }
        // Animate current widths toward targets.
        let mut animating = false;
        for (page, target, _) in &targets {
            let cur = self.nav_widths.entry(*page).or_insert(*target);
            let next = *cur + (*target - *cur) * (1.0 - (-14.0 * dt).exp());
            if (next - *target).abs() < 0.4 {
                *cur = *target;
            } else {
                *cur = next;
                animating = true;
            }
        }
        if animating {
            ui.ctx().request_repaint();
        }
        let widths: Vec<f32> = targets
            .iter()
            .map(|(p, _, _)| self.nav_widths.get(p).copied().unwrap_or(36.0))
            .collect();
        ui.horizontal(|ui| {
            let spacing = if pages.len() > 9 { 2.0 } else { 3.0 };
            ui.spacing_mut().item_spacing.x = spacing;
            let est_w: f32 = widths.iter().sum::<f32>() + (pages.len() as f32 - 1.0) * spacing;
            ui.add_space(((ui.available_width() - est_w) / 2.0).max(0.0));
            for (i, page) in pages.iter().enumerate() {
                let selected = self.page == *page;
                let label_w = targets[i].2;
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(widths[i], 32.0), egui::Sense::click());
                let hover = ui.ctx().animate_bool(resp.id.with("h"), resp.hovered());
                let fill = if selected {
                    accent.gamma_multiply(0.22)
                } else {
                    theme::card().gamma_multiply(0.4 + hover * 0.9)
                };
                ui.painter().rect_filled(rect, 16.0, fill);
                let fg = if selected { accent } else { theme::text_dim() };
                if selected {
                    // Icon+label group centered in the fit pill;
                    // label fades in as the pill grows.
                    let group_w = 17.0 + 6.0 + label_w;
                    let start_x = rect.center().x - group_w / 2.0;
                    icons::draw(
                        ui.painter(),
                        egui::pos2(start_x + 8.5, rect.center().y),
                        page.icon(),
                        17.0,
                        fg,
                    );
                    let grow =
                        ((widths[i] - 32.0) / (targets[i].1 - 32.0).max(1.0)).clamp(0.0, 1.0);
                    ui.painter().text(
                        egui::pos2(start_x + 23.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        page.label(),
                        egui::FontId::proportional(12.5),
                        fg.gamma_multiply(grow),
                    );
                } else {
                    icons::draw(ui.painter(), rect.center(), page.icon(), 18.0, fg);
                }
                let resp = theme::pointer(resp).on_hover_text(page.label());
                if resp.clicked() && !selected {
                    self.page = *page;
                    if *page == Page::Devices {
                        let _ = self.devices_cmd.send(DeviceCmd::Refresh);
                    }
                    if *page == Page::Clipboard {
                        let _ = self.clip_cmd.send(ClipCmd::Refresh);
                    }
                    self.page_changed_at = Instant::now();
                    self.force_open_until = None;
                }
            }
        });
    }
}

fn bar_ui(
    ui: &mut egui::Ui,
    icon: crate::icons::Icon,
    level: f32,
    label: String,
    accent: egui::Color32,
) {
    // Icon + flexible bar + fixed-width percent, vertically
    // centered, nothing clipped at either end (v10).
    ui.horizontal_centered(|ui| {
        icons::ui_icon(ui, icon, 19.0, theme::text());
        ui.add_space(6.0);
        let label_w = 46.0;
        let bar_w = (ui.available_width() - label_w - 10.0).clamp(60.0, 150.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(bar_w, 6.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 3.0, theme::card_hover());
        let mut fill = rect;
        fill.set_width(rect.width() * level.clamp(0.0, 1.0));
        if fill.width() > 0.5 {
            ui.painter().rect_filled(fill, 3.0, accent);
        }
        ui.add_space(4.0);
        ui.add_sized(
            [label_w, 20.0],
            egui::Label::new(
                egui::RichText::new(label)
                    .size(13.0)
                    .strong()
                    .color(theme::text()),
            )
            .selectable(false),
        );
    });
}
