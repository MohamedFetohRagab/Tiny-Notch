use crate::icons;
use crate::lyrics::Lyrics;
use crate::state::{MediaCmd, MediaState};
use crate::theme;
use eframe::egui;
use std::sync::mpsc::Sender;

/// Music page v21, redesigned after the wyspa/Ripple Island
/// screenshot the user sent (MIT, style inspiration only):
/// Album art is a SQUARE left panel, vertically centered in
/// the content area (user 27 Dec 22:29: square, not a
/// rectangle); title right with the lyrics
/// toggle beside it in the same row (struck through when off,
/// synced with Settings); title only plus one small artist
/// line (no album, user 27 Dec 22:34); a small-font lyrics
/// area under the title exists ONLY while lyrics are enabled
/// (disabled = the space collapses entirely); OUR normal Spotify-style seek bar (4px, white played,
/// gray remaining, round thumb) unchanged; times under it;
/// transport buttons wide across the remaining area under the
/// bar. NO volume control at all (user feedback 27 Dec 22:26).
/// Beats keep animating across the whole page background
/// (user request), behind everything, flat on pause.
/// On the Glass style an album-colour gradient tints the page.
#[allow(clippy::too_many_arguments)]
pub fn ui(
    ui: &mut egui::Ui,
    media: &MediaState,
    thumb: Option<&egui::TextureHandle>,
    cmd: &Sender<MediaCmd>,
    accent: egui::Color32,
    lyrics: Option<&Lyrics>,
    show_lyrics: &mut bool,
    art_tint: Option<egui::Color32>,
) -> bool {
    // Returns true when the lyrics toggle changed (caller saves).
    let mut changed = false;
    if !media.has_session || (media.title.is_empty() && media.artist.is_empty() && !media.playing) {
        theme::empty_state(
            ui,
            icons::MUSIC,
            "Nothing playing",
            "Play something in YouTube, Spotify, Anghami, or any app",
            accent,
        );
        return changed;
    }
    let time = ui.input(|i| i.time) as f32;
    let playing = effective_playing(ui, media);
    let full = ui.max_rect();
    let (area, _) = ui.allocate_exact_size(full.size(), egui::Sense::hover());
    let left = area.min.x;
    let right = area.max.x;

    // Glass tint gradient from the album colour (v21).
    if theme::is_glass() {
        if let Some(tint) = art_tint {
            let bands = 16;
            for i in 0..bands {
                let t = i as f32 / bands as f32;
                let y0 = area.min.y + area.height() * t;
                let y1 = area.min.y + area.height() * (t + 1.0 / bands as f32);
                let alpha = 0.34 * (1.0 - t * 0.70);
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(left - 10.0, y0),
                        egui::pos2(right + 10.0, y1 + 1.0),
                    ),
                    0.0,
                    tint.gamma_multiply(alpha),
                );
            }
        }
    }
    background_beats(ui.painter(), area, time, playing, accent);

    // Transport row height at the bottom of the right column.
    // Album art: SQUARE, vertically centered in its area
    // (user 27 Dec 22:29 — not a rectangle). Side keeps the
    // left column width from the approved preview so the
    // right column keeps its room.
    let cards_h = 52.0;
    let art_side = (area.height() * 0.86)
        .min(area.width() * 0.42)
        .min(area.height());
    let art_w = art_side;
    let art_h = art_side;
    let art_rect = egui::Rect::from_center_size(
        egui::pos2(left + art_side / 2.0, area.center().y),
        egui::vec2(art_side, art_side),
    );
    // One aligned block (user 27 Dec 22:39): the right column
    // (title, lyrics toggle/lines, seek bar, transport) shares
    // the art box's exact top and bottom edges — title never
    // sits above the art, transport never below it.
    let block_top = art_rect.min.y;
    let block_bottom = art_rect.max.y;
    let cards_y = block_bottom - cards_h;
    ui.painter().rect_filled(
        art_rect.translate(egui::vec2(0.0, 4.0)),
        theme::RADIUS_LARGE,
        egui::Color32::from_black_alpha(38),
    );
    if let Some(tex) = thumb {
        // Cover-crop via UVs so the panel fills without stretching.
        let ts = tex.size_vec2();
        let scale = (art_w / ts.x).max(art_h / ts.y);
        let vis = egui::vec2(art_w / (ts.x * scale), art_h / (ts.y * scale));
        let uv = egui::Rect::from_center_size(egui::pos2(0.5, 0.5), vis);
        // Overflow hidden (user 27 Dec 22:34): clip strictly
        // to the rounded art box so no corner of the image
        // can spill outside it.
        let mut art_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(art_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        art_ui.set_clip_rect(art_rect);
        art_ui.put(
            art_rect,
            egui::Image::new(tex)
                .uv(uv)
                .maintain_aspect_ratio(false)
                .fit_to_exact_size(egui::vec2(art_w, art_h))
                .corner_radius(theme::RADIUS_LARGE),
        );
    } else {
        theme::surface(
            ui.painter(),
            art_rect,
            theme::RADIUS_LARGE,
            theme::card_hover(),
            0.0,
            0.0,
        );
        icons::draw(ui.painter(), art_rect.center(), icons::MUSIC, 40.0, accent);
    }
    ui.painter().rect_stroke(
        art_rect,
        theme::RADIUS_LARGE,
        egui::Stroke::new(theme::BORDER_W_THIN, theme::highlight()),
        egui::StrokeKind::Inside,
    );

    let text_x = left + art_w + theme::SPACE_LG;
    let text_w = (right - text_x).max(90.0);
    let title = if media.title.is_empty() {
        "Unknown title"
    } else {
        &media.title
    };
    let live_pos = live_position(ui, media, playing);

    // Title / artist / lyrics start exactly at the art box's
    // top edge (aligned block, user 27 Dec 22:39).
    let mut y = block_top;
    let line =
        |ui: &mut egui::Ui, y: f32, text: &str, size: f32, strong: bool, color: egui::Color32| {
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(egui::Rect::from_min_size(
                        egui::pos2(text_x, y),
                        egui::vec2(text_w, size + 6.0),
                    ))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            let mut rt = egui::RichText::new(crate::arabic::shape(&theme::preview_line(text)))
                .size(size)
                .color(color);
            if strong {
                rt = rt.strong();
            }
            theme::one_line(&mut child, rt, text_w);
        };
    // Title row: song title, lyrics toggle beside it in the
    // same flow at the right end (user 27 Dec 22:26).
    let toggle_rect =
        egui::Rect::from_min_size(egui::pos2(right - 40.0, y), egui::vec2(40.0, 34.0));
    {
        let title_w = (text_w - 48.0).max(60.0);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(egui::Rect::from_min_size(
                    egui::pos2(text_x, y),
                    egui::vec2(title_w, 23.0),
                ))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        theme::one_line(
            &mut child,
            egui::RichText::new(crate::arabic::shape(&theme::preview_line(title)))
                .size(17.0)
                .strong()
                .color(theme::text()),
            title_w,
        );
    }
    if lyrics_toggle(ui, toggle_rect, *show_lyrics, accent) {
        *show_lyrics = !*show_lyrics;
        changed = true;
    }
    y += 26.0;
    // Title only + one small artist line; no album line
    // (user 27 Dec 22:34: not lots of info).
    if !media.artist.is_empty() {
        line(
            ui,
            y,
            &media.artist,
            theme::TYPE_CAPTION,
            false,
            theme::text_dim(),
        );
        y += 16.0;
    }
    // Lyrics area: exists only while enabled, very small
    // font; disabled = no space at all (layout collapses).
    if *show_lyrics {
        y += 6.0;
        if let Some(lyrics) = lyrics {
            let (cur, next) = lyrics.current_next(live_pos, media.duration_secs);
            if let Some(cur) = cur {
                line(ui, y, cur, theme::TYPE_CAPTION, true, theme::text());
                y += 15.0;
            }
            if let Some(next) = next {
                line(ui, y, next, theme::TYPE_FAINT, false, theme::text_faint());
            }
        }
    }

    // Normal seek bar + times, pinned above transport.
    if media.duration_secs > 1.0 {
        let seek_rect =
            egui::Rect::from_min_size(egui::pos2(text_x, cards_y - 40.0), egui::vec2(text_w, 18.0));
        seek_bar(ui, seek_rect, media, live_pos, cmd, accent);
        let times_y = cards_y - 16.0;
        let font = egui::FontId::proportional(theme::TYPE_FAINT);
        ui.painter().text(
            egui::pos2(text_x, times_y),
            egui::Align2::LEFT_TOP,
            fmt_time(live_pos),
            font.clone(),
            theme::text_dim(),
        );
        let remaining = (media.duration_secs - live_pos).max(0.0);
        ui.painter().text(
            egui::pos2(right, times_y),
            egui::Align2::RIGHT_TOP,
            format!("-{}", fmt_time(remaining)),
            font,
            theme::text_dim(),
        );
    }

    // --- Transport: wide across the remaining area under the
    // music bar (right column full width). No volume control.
    let transport_rect =
        egui::Rect::from_min_size(egui::pos2(text_x, cards_y), egui::vec2(text_w, cards_h));
    glass_card(ui.painter(), transport_rect);
    let glyphs = [
        (icons::PREVIOUS, 0),
        (if playing { icons::PAUSE } else { icons::PLAY }, 1),
        (icons::NEXT, 2),
    ];
    let slot = text_w / 3.0;
    for (i, (glyph, action)) in glyphs.iter().enumerate() {
        let rect = egui::Rect::from_min_size(
            egui::pos2(text_x + slot * i as f32, cards_y),
            egui::vec2(slot, cards_h),
        );
        if transport_button(ui, rect, glyph, i == 1, accent) {
            if *action == 1 {
                set_play_override(ui, media, !playing);
            }
            let _ = cmd.send(match action {
                0 => MediaCmd::Previous,
                2 => MediaCmd::Next,
                _ => MediaCmd::PlayPause,
            });
        }
    }

    if playing {
        ui.ctx().request_repaint();
    }
    changed
}

/// Lyrics on/off button on the music page itself: quote icon
/// in a soft pill; accent-tinted when on, dim with a diagonal
/// slash through it when off (user request 27 Dec).
fn lyrics_toggle(ui: &mut egui::Ui, rect: egui::Rect, on: bool, accent: egui::Color32) -> bool {
    let resp =
        theme::pointer(ui.interact(rect, ui.id().with("lyrics-toggle"), egui::Sense::click()))
            .on_hover_text(if on { "Lyrics on" } else { "Lyrics off" });
    let (hover, press) = theme::interaction(ui, &resp);
    let fill = if on {
        accent.gamma_multiply(0.20 + hover * 0.10)
    } else {
        theme::card().gamma_multiply(0.4 + hover * 0.6)
    };
    theme::surface(ui.painter(), rect, theme::RADIUS_MEDIUM, fill, hover, press);
    if on {
        ui.painter().rect_stroke(
            rect.shrink(press * 0.5),
            theme::RADIUS_MEDIUM,
            egui::Stroke::new(theme::BORDER_W, accent.gamma_multiply(0.5)),
            egui::StrokeKind::Inside,
        );
    }
    theme::focus_ring(ui.painter(), rect, theme::RADIUS_MEDIUM, &resp, accent);
    let color = if on { accent } else { theme::text_faint() };
    icons::draw(ui.painter(), rect.center(), icons::LYRICS, 20.0, color);
    if !on {
        // Struck through: slash across the whole icon.
        let a = egui::pos2(rect.min.x + 9.0, rect.max.y - 8.0);
        let b = egui::pos2(rect.max.x - 9.0, rect.min.y + 8.0);
        ui.painter()
            .line_segment([a, b], egui::Stroke::new(2.6_f32, theme::bg()));
        ui.painter()
            .line_segment([a, b], egui::Stroke::new(1.6_f32, theme::text_dim()));
    }
    resp.clicked()
}

fn glass_card(painter: &egui::Painter, rect: egui::Rect) {
    // Shared surface recipe: fill, very thin rim (user
    // 27 Dec 22:29), restrained top highlight.
    theme::surface(painter, rect, theme::RADIUS_LARGE, theme::card(), 0.0, 0.0);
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
    let resp = ui.interact(
        rect,
        ui.id().with("seek-bar"),
        egui::Sense::click_and_drag(),
    );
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
    // OUR normal seek bar, unchanged (Spotify style, v13):
    // 4px bar, white played, gray remaining, always-visible
    // round thumb that grows on hover/drag. User 27 Dec 22:26
    // explicitly asked for this back instead of the waveform.
    let bar_h = 4.0 + grow * 2.0;
    let bar = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), bar_h));
    ui.painter()
        .rect_filled(bar, bar_h / 2.0, theme::text_faint().gamma_multiply(0.45));
    let fill_w = bar.width() * frac;
    if fill_w > 0.5 {
        let fill = egui::Rect::from_min_size(bar.min, egui::vec2(fill_w.max(bar_h), bar_h));
        let color = theme::text().lerp_to_gamma(accent, grow);
        ui.painter().rect_filled(fill, bar_h / 2.0, color);
    }
    let thumb_r = 6.0 + grow * 2.0;
    let cx = (rect.min.x + rect.width() * frac).clamp(rect.min.x + thumb_r, rect.max.x - thumb_r);
    ui.painter().circle_filled(
        egui::pos2(cx, rect.center().y + 1.0),
        thumb_r,
        egui::Color32::from_black_alpha(40),
    );
    ui.painter()
        .circle_filled(egui::pos2(cx, rect.center().y), thumb_r, theme::text());
    ui.painter().circle_stroke(
        egui::pos2(cx, rect.center().y),
        thumb_r - 0.5,
        egui::Stroke::new(theme::BORDER_W_THIN, theme::border()),
    );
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
    format!(
        "{}|{}|{:.0}",
        media.title, media.artist, media.duration_secs
    )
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
    let resp = ui.interact(
        rect,
        ui.id().with(("transport", rect.min.x as i32)),
        egui::Sense::click(),
    );
    let resp = theme::pointer(resp);
    let hover = ui.ctx().animate_bool(resp.id.with("h"), resp.hovered());
    let press = ui
        .ctx()
        .animate_bool(resp.id.with("p"), resp.is_pointer_button_down_on());
    let scale = 1.0 + hover * 0.08 - press * 0.08;
    let center = rect.center();
    // v21: glyphs sit directly in the glass card like the
    // screenshot; hover shows a soft circle behind the glyph.
    if hover > 0.01 {
        ui.painter().circle_filled(
            center,
            21.0 - press * 1.5,
            theme::card_hover().gamma_multiply(hover),
        );
    }
    if resp.has_focus() {
        ui.painter().circle_stroke(
            center,
            22.5,
            egui::Stroke::new(1.5_f32, accent.gamma_multiply(0.85)),
        );
    }
    let size = if primary { 27.0 } else { 23.0 } * scale;
    let color = if primary && hover > 0.5 {
        accent
    } else {
        theme::text()
    };
    draw_glyph(ui.painter(), center, glyph, size, color);
    resp.clicked()
}

/// Filled transport glyphs (Spotify/Apple style).
fn draw_glyph(
    painter: &egui::Painter,
    c: egui::Pos2,
    glyph: crate::icons::Icon,
    size: f32,
    color: egui::Color32,
) {
    let h = size / 2.0;
    let tri = |pts: [egui::Pos2; 3]| {
        painter.add(egui::Shape::convex_polygon(
            pts.to_vec(),
            color,
            egui::Stroke::NONE,
        ));
    };
    if glyph == icons::PLAY {
        tri([
            egui::pos2(c.x - h * 0.62, c.y - h),
            egui::pos2(c.x + h * 0.95, c.y),
            egui::pos2(c.x - h * 0.62, c.y + h),
        ]);
    } else if glyph == icons::PAUSE {
        for dx in [-h * 0.62, h * 0.18] {
            painter.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(c.x + dx, c.y - h),
                    egui::vec2(h * 0.44, size),
                ),
                2.0,
                color,
            );
        }
    } else if glyph == icons::NEXT {
        tri([
            egui::pos2(c.x - h * 0.85, c.y - h),
            egui::pos2(c.x + h * 0.55, c.y),
            egui::pos2(c.x - h * 0.85, c.y + h),
        ]);
        painter.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(c.x + h * 0.62, c.y - h),
                egui::vec2(h * 0.34, size),
            ),
            1.5,
            color,
        );
    } else if glyph == icons::PREVIOUS {
        tri([
            egui::pos2(c.x + h * 0.85, c.y - h),
            egui::pos2(c.x - h * 0.55, c.y),
            egui::pos2(c.x + h * 0.85, c.y + h),
        ]);
        painter.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(c.x - h * 0.96, c.y - h),
                egui::vec2(h * 0.34, size),
            ),
            1.5,
            color,
        );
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
            let bar = egui::Rect::from_min_max(egui::pos2(x, y1), egui::pos2(x + bar_w, y0));
            let base = if playing { 0.035 + wave * 0.05 } else { 0.03 };
            let alpha = base * (1.0 - 0.55 * seg as f32 / segs as f32); // strongest at bottom
            let radius = if seg == segs - 1 { bar_w / 2.0 } else { 0.0 };
            painter.rect_filled(bar, radius, accent.gamma_multiply(alpha));
        }
    }
}
