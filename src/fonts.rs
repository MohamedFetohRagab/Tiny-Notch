//! Load a clean Windows system font (Segoe UI) at runtime so the notch
//! matches the rest of Windows instead of egui's bundled default font.
//! Falls back silently to egui's defaults if the files are missing
//! (non-Windows, unusual install). Default fonts stay in the fallback
//! chain so emoji and Arabic still render.

use eframe::egui;
use std::sync::Arc;

/// Family name used for the clock (Segoe UI Semibold when available).
pub fn clock_family() -> egui::FontFamily {
    egui::FontFamily::Name("clock".into())
}

fn read_windows_font(file: &str) -> Option<Vec<u8>> {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_string());
    std::fs::read(format!(r"{windir}\Fonts\{file}")).ok()
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    // Segoe UI regular for the whole UI, Semibold for the clock.
    let regular = read_windows_font("SegUIVar.ttf")
        .or_else(|| read_windows_font("segoeui.ttf"));
    let semibold = read_windows_font("seguisb.ttf").or_else(|| read_windows_font("segoeuib.ttf"));

    if let Some(bytes) = regular {
        fonts.font_data.insert(
            "segoe-ui".to_owned(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, "segoe-ui".to_owned());
        }
    }
    if let Some(bytes) = semibold {
        fonts.font_data.insert(
            "segoe-ui-semibold".to_owned(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
    }

    // Clock family: semibold first, then regular, then egui defaults.
    let mut clock = Vec::new();
    if fonts.font_data.contains_key("segoe-ui-semibold") {
        clock.push("segoe-ui-semibold".to_owned());
    }
    if fonts.font_data.contains_key("segoe-ui") {
        clock.push("segoe-ui".to_owned());
    }
    if let Some(defaults) = fonts.families.get(&egui::FontFamily::Proportional) {
        for name in defaults {
            if !clock.contains(name) {
                clock.push(name.clone());
            }
        }
    }
    fonts.families.insert(clock_family(), clock);

    ctx.set_fonts(fonts);
}
