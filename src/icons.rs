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
pub fn draw(
    painter: &egui::Painter,
    center: egui::Pos2,
    icon: Icon,
    size: f32,
    color: egui::Color32,
) {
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
