//! Brim simple icon set v7: custom minimal geometry
//! (icons_data.rs) designed to stay readable at 14-20px.
//! v4's detailed Lucide glyphs rendered too thick/blobby at
//! small sizes, so v7 uses few-stroke glyphs and a thin stroke.
//! No icon font, no emoji, no Windows dependency: they render
//! identically on his machine, rounded and friendly to look at.

use crate::icons_data as data;
use eframe::egui;

pub type Icon = &'static [&'static [(f32, f32)]];

pub const MUSIC: Icon = data::MUSIC;
pub const BELL: Icon = data::BELL;
pub const HEADPHONE: Icon = data::HEADPHONE;
pub const BLUETOOTH: Icon = data::BLUETOOTH;
pub const PEN: Icon = data::PEN;
pub const DROP: Icon = data::DROP;
pub const SETTINGS: Icon = data::SETTINGS;
pub const PLAY: Icon = data::PLAY;
pub const PAUSE: Icon = data::PAUSE;
pub const PREVIOUS: Icon = data::PREVIOUS;
pub const NEXT: Icon = data::NEXT;
pub const TRASH: Icon = data::TRASH;
pub const CLOSE: Icon = data::CLOSE;
pub const CHECK: Icon = data::CHECK;
pub const VOLUME: Icon = data::VOLUME;
pub const MUTE: Icon = data::MUTE;
pub const BRIGHTNESS: Icon = data::BRIGHTNESS;
pub const MIC: Icon = data::MIC;
pub const KEYBOARD: Icon = data::KEYBOARD;
pub const GLOBE: Icon = data::GLOBE;
pub const SNOOZE: Icon = data::SNOOZE;
#[allow(dead_code)]
pub const ERASER: Icon = data::ERASER;
pub const CLOCK: Icon = data::CLOCK;
pub const TIMER: Icon = data::TIMER;
pub const LIGHTNING: Icon = data::LIGHTNING;
pub const GRID: Icon = data::GRID;
#[allow(dead_code)]
pub const BOX: Icon = data::BOX;
pub const PLUS: Icon = data::PLUS;
pub const SAFE: Icon = data::SAFE;
pub const SEARCH: Icon = data::SEARCH;
pub const CLIPBOARD: Icon = data::CLIPBOARD;
pub const PIN: Icon = data::PIN;
pub const NOTE: Icon = data::NOTE;
pub const CAMERA: Icon = data::CAMERA;
pub const VIDEO: Icon = data::VIDEO;
pub const FOLDER: Icon = data::FOLDER;
pub const SQUARE: Icon = data::SQUARE;

/// Battery icon matching charge state.
pub fn battery(percent: Option<u8>, charging: bool) -> Icon {
    if charging {
        data::BATTERY_CHARGING
    } else if percent.map(|p| p <= 20).unwrap_or(false) {
        data::BATTERY_LOW
    } else {
        data::BATTERY
    }
}

/// Draw an icon centered at `center`, `size` px tall (24-unit
/// grid). Stroke is optically scaled (1.55 grid units, clamped
/// 0.9..=2.0px): small glyphs stay open instead of blobbing,
/// large ones do not turn spindly.
/// Each polyline is one egui line shape (round joins from the
/// tessellator); v4 drew a filled circle at every flattened
/// point, which is what made icons look fat at small sizes.
/// Raster alpha-mask icons (Lucide outline, 96px,
/// white on transparent, tinted at draw time). The user
/// rejected the polyline pin/trash/clipboard twice: at
/// 16-18px egui line tessellation + the thin optical stroke
/// looked wobbly. A supersampled mask downscaled by the GPU
/// stays clean at any DPI. Same assets in the pen column.
fn raster_png(icon: Icon) -> Option<(&'static str, &'static [u8])> {
    // Icon is a slice pointer; compare identity with the
    // three card icons (all callers pass the constants).
    if std::ptr::eq(icon, data::PIN) {
        Some(("lucide-pin", crate::icon_masks::PIN))
    } else if std::ptr::eq(icon, data::TRASH) {
        Some(("lucide-trash", crate::icon_masks::TRASH))
    } else if std::ptr::eq(icon, data::CLIPBOARD) {
        Some(("lucide-clipboard", crate::icon_masks::CLIPBOARD))
    } else if std::ptr::eq(icon, data::NOTE) {
        Some(("lucide-note", crate::icon_masks::NOTE))
    } else if std::ptr::eq(icon, data::CAMERA) {
        Some(("lucide-camera", crate::icon_masks::CAMERA))
    } else if std::ptr::eq(icon, data::VIDEO) {
        Some(("lucide-video", crate::icon_masks::VIDEO))
    } else if std::ptr::eq(icon, data::FOLDER) {
        Some(("lucide-folder", crate::icon_masks::FOLDER))
    } else if std::ptr::eq(icon, data::SQUARE) {
        Some(("lucide-square", crate::icon_masks::SQUARE))
    } else {
        None
    }
}

fn draw_raster(
    painter: &egui::Painter,
    center: egui::Pos2,
    name: &str,
    png: &[u8],
    size: f32,
    color: egui::Color32,
) -> bool {
    let ctx = painter.ctx();
    let id = egui::Id::new(("brim-raster-icon", name));
    // HANG FIX (31 Dec 2026, user: hover -> "program not
    // responding" instantly): never call load_texture inside
    // ctx.data_mut. data_mut holds egui's context WRITE lock;
    // load_texture reads input (context READ lock) — same
    // thread, non-reentrant RwLock = self-deadlock on the
    // first frame a raster icon is drawn (the nav clipboard
    // icon, i.e. first hover/expand). Cache check, decode +
    // load, and cache insert are three separate steps with
    // no lock held across load_texture.
    let cached: Option<egui::TextureHandle> =
        ctx.data_mut(|d| d.get_temp::<Option<egui::TextureHandle>>(id).flatten());
    let tex = match cached {
        Some(tex) => tex,
        None => {
            let Some(img) = image::load_from_memory(png).ok().map(|i| i.to_rgba8()) else {
                return false;
            };
            let (w, h) = img.dimensions();
            if w == 0 || h == 0 || w > 256 || h > 256 {
                return false;
            }
            let tex = ctx.load_texture(
                name,
                egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw()),
                egui::TextureOptions::LINEAR,
            );
            ctx.data_mut(|d| d.insert_temp(id, Some(tex.clone())));
            tex
        }
    };
    let rect = egui::Rect::from_center_size(center, egui::vec2(size, size));
    painter.add(egui::Shape::image(
        tex.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        color,
    ));
    true
}

pub fn draw(
    painter: &egui::Painter,
    center: egui::Pos2,
    icon: Icon,
    size: f32,
    color: egui::Color32,
) {
    if let Some((name, png)) = raster_png(icon) {
        // Slight nudge up so optical size matches neighbors.
        if draw_raster(painter, center, name, png, size * 1.12, color) {
            return;
        }
    }
    let scale = size / 24.0;
    let origin = egui::pos2(center.x - 12.0 * scale, center.y - 12.0 * scale);
    let width = (1.55 * scale).clamp(0.9, 2.0);
    let stroke = egui::Stroke::new(width, color);
    for poly in icon {
        let pts: Vec<egui::Pos2> = poly
            .iter()
            .map(|(x, y)| egui::pos2(origin.x + x * scale, origin.y + y * scale))
            .collect();
        if pts.len() >= 2 {
            painter.add(egui::Shape::line(pts, stroke));
        } else if let Some(pt) = pts.first() {
            // Single-point polyline = a dot (e.g. bell clapper).
            painter.circle_filled(*pt, width * 0.75, color);
        }
    }
}

/// Allocate a square slot in the layout and draw the icon in it.
pub fn ui_icon(ui: &mut egui::Ui, icon: Icon, size: f32, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    draw(ui.painter(), rect.center(), icon, size, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regression (31 Dec 2026 hang): first raster-icon draw
    /// deadlocked the UI thread (load_texture inside
    /// ctx.data_mut). Drawing must complete, twice (cold +
    /// cached path).
    #[test]
    fn raster_icon_draw_does_not_deadlock() {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            draw(
                &painter,
                egui::pos2(20.0, 20.0),
                CLIPBOARD,
                18.0,
                egui::Color32::WHITE,
            );
            draw(
                &painter,
                egui::pos2(40.0, 20.0),
                TRASH,
                18.0,
                egui::Color32::WHITE,
            );
            draw(
                &painter,
                egui::pos2(60.0, 20.0),
                PIN,
                18.0,
                egui::Color32::WHITE,
            );
            // Second pass hits the cache.
            draw(
                &painter,
                egui::pos2(20.0, 40.0),
                CLIPBOARD,
                18.0,
                egui::Color32::WHITE,
            );
        });
    }
}
