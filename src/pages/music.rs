use crate::icons;
use crate::state::{MediaCmd, MediaState};
use crate::theme;
use eframe::egui;
use std::sync::mpsc::Sender;

/// Music page (v11 precise grid):
/// - 64x64 square art, cover-filled edge to edge (texture is
///   pre-cropped square at decode; maintain_aspect_ratio(false)
///   so egui cannot letterbox it — that was the v8-v10 bug).
/// - Title/artist block aligned to the art's top/bottom.
/// - Full-width instant seek bar aligned with art left edge
///   and content right edge; times under the bar (v12).
/// - Transport centered. v13: NO background beats anywhere near
///   the seek bar (dots before the thumb ruined position
///   readability); a small equalizer sits top-right instead.
/// - Seek bar is Spotify-style: 4px track, white played,
///   white-0.25 remaining, always-visible round thumb.
pub fn ui(
    ui: &mut egui::Ui,
    media: &MediaState,
    thumb: Option<&egui::TextureHandle>,
    cmd: &Sender<MediaCmd>,
    accent: egui::Color32,
) {
    if !media.has_session || (media.title.is_empty() && media.artist.is_empty()) {
        theme::empty_state(
            ui,
            icons::MUSIC,
            "Nothing playing",
            "Play something in YouTube, Spotify, or any app",
            accent,
        );
        return;
    }
    let time = ui.input(|i| i.time) as f32;
    // Optimistic play/pause (v14): icon/state flip the instant
    // the button is pressed, reconciled when the session poll
    // confirms (or after 2s, or on track change).
    let playing = effective_playing(ui, media);
    let full = ui.max_rect();

    // Reserve the whole content area; lay out on an exact grid.
    let (area, _) = ui.allocate_exact_size(full.size(), egui::Sense::hover());
    let left = area.min.x;
    let right = area.max.x;
    let top = area.min.y;

    // --- Beats: FULL page background (v15 user request):
    // full width, full height, behind everything, light blue,
    // animated while playing, flat/stopped on pause. Drawn
    // first; seek bar + thumb draw on top with a soft scrim
    // behind the bar zone so position stays unmistakable.
    background_beats(ui.painter(), area, time, playing, accent);

    // --- Art: exact 64x64 square at top-left. ---
    let art = 64.0;
    let art_rect = egui::Rect::from_min_size(egui::pos2(left, top), egui::vec2(art, art));
    if let Some(tex) = thumb {
        ui.put(
            art_rect,
            egui::Image::new(tex)
                .maintain_aspect_ratio(false)
                .fit_to_exact_size(egui::vec2(art, art))
                .corner_radius(14.0),
        );
    } else {
        ui.painter().rect_filled(art_rect, 14.0, theme::card_hover());
        icons::draw(ui.painter(), art_rect.center(), icons::MUSIC, 28.0, accent);
    }
    if playing {
        ui.painter().rect_stroke(
            art_rect,
            14.0,
            egui::Stroke::new(1.5_f32, accent.gamma_multiply(0.55)),
            egui::StrokeKind::Inside,
        );
    }

    // --- Title/artist aligned with the art block. ---
    let text_x = left + art + 14.0;
    // Reserve top-right corner for the mini equalizer.
    let text_w = (right - text_x).max(80.0);
    let title = if media.title.is_empty() {
        "Unknown title"
    } else {
        &media.title
    };
    let mut text_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_size(
                egui::pos2(text_x, top + 9.0),
                egui::vec2(text_w, art - 9.0),
            ))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    theme::one_line(
        &mut text_ui,
        egui::RichText::new(crate::arabic::shape(&theme::preview_line(title)))
            .size(15.5)
            .strong()
            .color(theme::text()),
        text_w,
    );
    if !media.artist.is_empty() {
        text_ui.add_space(3.0);
        theme::one_line(
            &mut text_ui,
            egui::RichText::new(crate::arabic::shape(&media.artist))
                .size(12.5)
                .color(theme::text_dim()),
            text_w,
        );
    }


    // --- Seek bar: full width, left edge = art left edge. ---
    // Instant (live extrapolated position), Spotify-style bar
    // (v13), song times UNDER the bar (current left, total right).
    let seek_y = top + art + 14.0;
    let live_pos = live_position(ui, media, playing);
    if media.duration_secs > 1.0 {
        let seek_rect = egui::Rect::from_min_size(
            egui::pos2(left, seek_y),
            egui::vec2(right - left, 20.0),
        );
        // Soft scrim so beats never fight the bar/thumb.
        let scrim = egui::Rect::from_min_size(
            egui::pos2(left - 6.0, seek_y - 3.0),
            egui::vec2(right - left + 12.0, 42.0),
        );
        ui.painter().rect_filled(scrim, 12.0, theme::bg().gamma_multiply(0.55));
        seek_bar(ui, seek_rect, media, live_pos, cmd, accent);
        let times_y = seek_y + 21.0;
        let font = egui::FontId::proportional(11.0);
        ui.painter().text(
            egui::pos2(left, times_y),
            egui::Align2::LEFT_TOP,
            fmt_time(live_pos),
            font.clone(),
            theme::text_dim(),
        );
        ui.painter().text(
            egui::pos2(right, times_y),
            egui::Align2::RIGHT_TOP,
            fmt_time(media.duration_secs),
            font,
            theme::text_dim(),
        );
    }

    // --- Transport (v15 revision): prev/next stay glassy
    // circles as before; Play/Pause is a BIG accent pill,
    // noticeably larger than the others (user's idea). The
    // v15 all-circular white design was rejected.
    let transport_y = seek_y + 46.0;
    // v16 Spotify/Apple-style: big white play circle (64),
    // prev/next plain filled glyphs with hover circle only.
    let side = 48.0f32;
    let play_w = 64.0f32;
    let play_h = 64.0f32;
    let gap = 26.0f32;
    let total_w = side + gap + play_w + gap + side;
    let mut x = left + ((right - left) - total_w) / 2.0;
    for (i, (glyph, action)) in [
        (icons::PREVIOUS, 0),
        (if playing { icons::PAUSE } else { icons::PLAY }, 1),
        (icons::NEXT, 2),
    ]
    .iter()
    .enumerate()
    {
        let (w, h) = if i == 1 { (play_w, play_h) } else { (side, side) };
        let rect = egui::Rect::from_min_size(
            egui::pos2(x, transport_y + (play_h - h) / 2.0),
            egui::vec2(w, h),
        );
        if transport_button(ui, rect, *glyph, i == 1, accent) {
            if *action == 1 {
                set_play_override(ui, media, !playing);
            }
            let _ = cmd.send(match action {
                0 => MediaCmd::Previous,
                2 => MediaCmd::Next,
                _ => MediaCmd::PlayPause,
            });
        }
        x += w + gap;
    }
    if playing {
        ui.ctx().request_repaint();
    }
}

/// Interactive seek bar: click or drag to jump in the song.
/// Hover grows the bar and shows a thumb; pointer cursor.
/// While dragging, the fill follows the mouse (preview stored
/// in egui memory); the seek command fires on release/click.
/// If the session reports seeking disabled, the bar still
/// tries (some apps lie) but shows no thumb affordance change.
fn seek_bar(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    media: &MediaState,
    live_pos: f64,
    cmd: &Sender<MediaCmd>,
    accent: egui::Color32,
) {
    let resp = ui.interact(rect, ui.id().with("seek-bar"), egui::Sense::click_and_drag());
    let resp = theme::pointer(resp);
    let preview_id = ui.id().with("seek-preview");
    let sent_id = ui.id().with("seek-last-sent");
    let frac_now = (live_pos / media.duration_secs).clamp(0.0, 1.0) as f32;

    let pointer_frac = resp
        .interact_pointer_pos()
        .map(|p| ((p.x - rect.min.x) / rect.width()).clamp(0.0, 1.0));
    if resp.dragged() || resp.drag_started() {
        if let Some(f) = pointer_frac {
            ui.memory_mut(|m| m.data.insert_temp(preview_id, f));
            // Instant seek while dragging (throttled to ~7/s so
            // the session is not flooded), not only on release.
            let now = ui.input(|i| i.time);
            let last: f64 = ui.memory(|m| m.data.get_temp(sent_id)).unwrap_or(0.0);
            if now - last > 0.14 {
                ui.memory_mut(|m| m.data.insert_temp(sent_id, now));
                let _ = cmd.send(MediaCmd::Seek(f as f64 * media.duration_secs));
            }
        }
    }
    let preview: Option<f32> = ui.memory(|m| m.data.get_temp(preview_id));
    if resp.drag_stopped() || resp.clicked() {
        if let Some(f) = preview.or(pointer_frac) {
            let target = f as f64 * media.duration_secs;
            // Anchor the bar at the seek target immediately so it
            // does not snap back to the pre-seek position while
            // the session catches up (v14 instant seek).
            set_anchor(ui, media, target);
            let _ = cmd.send(MediaCmd::Seek(target));
        }
        ui.memory_mut(|m| m.data.remove::<f32>(preview_id));
    }
    let frac = preview.unwrap_or(frac_now);

    let active = resp.hovered() || resp.dragged();
    let grow = ui.ctx().animate_bool(resp.id.with("grow"), active);
    // Spotify-style (v13): thin 4px track, played portion white
    // (accent on hover/drag, like Spotify's green), remaining
    // white at 0.25 alpha, and a clear round thumb ALWAYS
    // visible at the exact position — position unmistakable,
    // nothing else drawn near the bar.
    let bar_h = 4.0;
    let bar = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), bar_h));
    ui.painter()
        .rect_filled(bar, bar_h / 2.0, egui::Color32::from_white_alpha(64));
    let fill_w = bar.width() * frac;
    if fill_w > 0.5 {
        let fill = egui::Rect::from_min_size(bar.min, egui::vec2(fill_w.max(bar_h), bar_h));
        let played = if active { accent } else { egui::Color32::WHITE };
        ui.painter().rect_filled(fill, bar_h / 2.0, played);
    }
    let thumb_r = 6.0 + grow * 1.5;
    let cx = (rect.min.x + rect.width() * frac).clamp(rect.min.x + thumb_r, rect.max.x - thumb_r);
    ui.painter().circle_filled(
        egui::pos2(cx, rect.center().y),
        thumb_r,
        egui::Color32::WHITE,
    );
}

fn lerp_color(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    egui::Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Smooth monotonic position (v14). The old code extrapolated
/// in the media thread from LastUpdatedTime AND again in the UI
/// from received_at: double-counted time, bar ran ahead, froze
/// at the thread's 5s age cap, then jumped — "sometimes correct,
/// sometimes hangs". Now a single UI anchor:
/// - predicted = anchor + elapsed while playing (never freezes
///   even if the browser stops updating its timeline),
/// - a poll within 2s of predicted does not move the bar
///   (no fighting/jitter), a larger gap (seek, track change)
///   re-anchors instantly,
/// - paused shows the reported position exactly.
#[derive(Clone)]
struct PosAnchor {
    key: String,
    pos: f64,
    at: f64,
    duration: f64,
}

fn anchor_key(media: &MediaState) -> String {
    format!("{}|{}|{:.0}", media.title, media.artist, media.duration_secs)
}

fn set_anchor(ui: &egui::Ui, media: &MediaState, pos: f64) {
    let now = ui.input(|i| i.time);
    ui.memory_mut(|m| {
        m.data.insert_temp(
            ui.id().with("pos-anchor"),
            PosAnchor {
                key: anchor_key(media),
                pos: pos.clamp(0.0, media.duration_secs.max(0.0)),
                at: now,
                duration: media.duration_secs,
            },
        )
    });
}

fn live_position(ui: &egui::Ui, media: &MediaState, playing: bool) -> f64 {
    let now = ui.input(|i| i.time);
    // Reported position, aged only by the (short) time since the
    // snapshot arrived, capped so a stale snapshot cannot run away.
    let mut reported = media.position_secs;
    if playing {
        if let Some(at) = media.received_at {
            reported += at.elapsed().as_secs_f64().min(0.35);
        }
    }
    if media.duration_secs > 0.0 {
        reported = reported.clamp(0.0, media.duration_secs);
    }
    let id = ui.id().with("pos-anchor");
    let anchor: Option<PosAnchor> = ui.memory(|m| m.data.get_temp(id));
    let key = anchor_key(media);
    let pos = match anchor {
        Some(a) if a.key == key && (a.duration - media.duration_secs).abs() < 1.0 => {
            if !playing {
                reported
            } else {
                let predicted = a.pos + (now - a.at).max(0.0);
                if (reported - predicted).abs() > 2.0 {
                    reported // seek / track jump: resync instantly
                } else {
                    predicted.max(a.pos) // monotonic, no fighting
                }
            }
        }
        _ => reported,
    };
    let pos = if media.duration_secs > 0.0 {
        pos.clamp(0.0, media.duration_secs)
    } else {
        pos.max(0.0)
    };
    ui.memory_mut(|m| {
        m.data.insert_temp(
            id,
            PosAnchor {
                key,
                pos,
                at: now,
                duration: media.duration_secs,
            },
        )
    });
    pos
}

/// Optimistic play/pause override: (playing, set_at, track key).
fn set_play_override(ui: &egui::Ui, media: &MediaState, playing: bool) {
    let now = ui.input(|i| i.time);
    ui.memory_mut(|m| {
        m.data.insert_temp(
            ui.id().with("play-override"),
            (playing, now, anchor_key(media)),
        )
    });
}

fn effective_playing(ui: &egui::Ui, media: &MediaState) -> bool {
    let id = ui.id().with("play-override");
    let over: Option<(bool, f64, String)> = ui.memory(|m| m.data.get_temp(id));
    if let Some((playing, at, key)) = over {
        let now = ui.input(|i| i.time);
        if key == anchor_key(media) && now - at < 2.0 {
            if media.playing == playing {
                ui.memory_mut(|m| m.data.remove::<(bool, f64, String)>(id));
            }
            return playing;
        }
        ui.memory_mut(|m| m.data.remove::<(bool, f64, String)>(id));
    }
    media.playing
}

fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Transport button (v15 revision): prev/next = quiet glassy
/// circles (as before); Play/Pause = big accent pill with a
/// large glyph, hover lift + press shrink.
fn transport_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    glyph: crate::icons::Icon,
    primary: bool,
    accent: egui::Color32,
) -> bool {
    let resp = ui.interact(rect, ui.id().with(("transport", rect.min.x as i32)), egui::Sense::click());
    let resp = theme::pointer(resp);
    let hover = ui.ctx().animate_bool(resp.id.with("h"), resp.hovered());
    let press = ui.ctx().animate_bool(resp.id.with("p"), resp.is_pointer_button_down_on());
    let scale = 1.0 + hover * 0.06 - press * 0.06;
    let center = rect.center();
    // v16: glyphs are FILLED shapes drawn here, not stroke icons.
    // The stroke NEXT icon showed a stray line inside on hover
    // (user screenshot); filled triangles/bars cannot do that.
    if primary {
        let r = rect.width() / 2.0 * scale;
        ui.painter().circle_filled(center + egui::vec2(0.0, 3.0), r, egui::Color32::from_black_alpha(80));
        ui.painter().circle_filled(center, r, egui::Color32::WHITE);
        draw_glyph(ui.painter(), center, glyph, 26.0 * scale, egui::Color32::from_rgb(10, 10, 12));
    } else {
        if hover > 0.01 {
            ui.painter().circle_filled(center, rect.width() / 2.0,
                theme::card_hover().gamma_multiply(hover));
        }
        let fg = if hover > 0.5 { theme::text() } else { theme::text_dim() };
        draw_glyph(ui.painter(), center, glyph, 24.0 * scale, fg);
    }
    let _ = accent;
    resp.clicked()
}

/// Filled transport glyphs (Spotify/Apple style).
fn draw_glyph(painter: &egui::Painter, c: egui::Pos2, glyph: crate::icons::Icon, size: f32, color: egui::Color32) {
    let h = size / 2.0;
    let tri = |pts: [egui::Pos2; 3]| {
        painter.add(egui::Shape::convex_polygon(pts.to_vec(), color, egui::Stroke::NONE));
    };
    if glyph == icons::PLAY {
        tri([egui::pos2(c.x - h * 0.62, c.y - h), egui::pos2(c.x + h * 0.95, c.y), egui::pos2(c.x - h * 0.62, c.y + h)]);
    } else if glyph == icons::PAUSE {
        for dx in [-h * 0.62, h * 0.18] {
            painter.rect_filled(egui::Rect::from_min_size(egui::pos2(c.x + dx, c.y - h), egui::vec2(h * 0.44, size)), 2.0, color);
        }
    } else if glyph == icons::NEXT {
        tri([egui::pos2(c.x - h * 0.85, c.y - h), egui::pos2(c.x + h * 0.55, c.y), egui::pos2(c.x - h * 0.85, c.y + h)]);
        painter.rect_filled(egui::Rect::from_min_size(egui::pos2(c.x + h * 0.62, c.y - h), egui::vec2(h * 0.34, size)), 1.5, color);
    } else if glyph == icons::PREVIOUS {
        tri([egui::pos2(c.x + h * 0.85, c.y - h), egui::pos2(c.x - h * 0.55, c.y), egui::pos2(c.x + h * 0.85, c.y + h)]);
        painter.rect_filled(egui::Rect::from_min_size(egui::pos2(c.x - h * 0.96, c.y - h), egui::vec2(h * 0.34, size)), 1.5, color);
    }
}

/// Full-background beats (v15 revision): subtler and cleaner
/// than the first attempt — wider bars, smooth slow waves,
/// low alpha, brighter toward the bottom (3 stacked segments
/// approximate a gradient). Behind everything; flat + faint
/// on pause. Seek bar zone keeps its scrim on top.
fn background_beats(
    painter: &egui::Painter,
    area: egui::Rect,
    time: f32,
    playing: bool,
    accent: egui::Color32,
) {
    let bars = 24;
    let gap = 6.0;
    let bar_w = ((area.width() - gap * (bars as f32 - 1.0)) / bars as f32).max(3.0);
    for i in 0..bars {
        let phase = i as f32 * 0.55;
        let wave = ((time * 2.6 + phase).sin() * 0.5 + 0.5) * 0.65
            + ((time * 1.3 + phase * 1.9).sin() * 0.5 + 0.5) * 0.35;
        let h = if playing {
            14.0 + wave * (area.height() * 0.72)
        } else {
            8.0
        };
        let x = area.min.x + i as f32 * (bar_w + gap);
        // Gradient: faint at the top of the bar, stronger at
        // the bottom edge of the page.
        let segs = 3;
        for seg in 0..segs {
            let y1 = area.max.y - h * (seg as f32 + 1.0) / segs as f32;
            let y0 = area.max.y - h * seg as f32 / segs as f32;
            let bar = egui::Rect::from_min_max(
                egui::pos2(x, y1),
                egui::pos2(x + bar_w, y0),
            );
            let base = if playing { 0.05 + wave * 0.07 } else { 0.04 };
            let alpha = base * (1.0 - 0.55 * seg as f32 / segs as f32); // strongest at bottom
            let radius = if seg == segs - 1 { bar_w / 2.0 } else { 0.0 };
            painter.rect_filled(bar, radius, accent.gamma_multiply(alpha));
        }
    }
}
