#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod arabic;
mod config;
mod fonts;
mod icons;
mod icons_data;
mod idle_gif;
mod log;
mod lyrics;
mod pages;
mod pen_overlay;
mod state;
mod theme;
mod win;

use eframe::egui;

fn app_icon() -> egui::IconData {
    let img = image::load_from_memory(include_bytes!("../assets/icon/icon-64.png"))
        .expect("embedded app icon")
        .to_rgba8();
    let (width, height) = img.dimensions();
    egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }
}

fn main() -> eframe::Result {
    log::init();
    log::install_panic_hook();
    log::info(&format!(
        "Tiny Notch {} starting",
        env!("CARGO_PKG_VERSION")
    ));
    if win::already_running() {
        log::info("another instance is already running; exiting");
        return Ok(());
    }
    // v9: ONE fixed-size transparent window for the app's whole
    // life. The pill animates inside it in the painter; the OS
    // window is never resized per frame (that was the collapse
    // jank). Clicks outside the pill pass through via
    // WS_EX_TRANSPARENT toggling + a pill-shaped window region
    // (v10; see win::update_click_through).
    // Initial placement on the primary display; app.rs
    // re-centers on display/DPI change after startup
    // (audit W-1/W-2), so this only needs to be right once.
    let screen_pts = win::screen_width() as f32 / win::dpi_scale().max(0.5);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Tiny Notch")
            .with_icon(app_icon())
            .with_inner_size([theme::WIN_W, theme::WIN_H])
            // Flush against the top screen edge, like a real notch: y = 0.
            .with_position([(screen_pts - theme::WIN_W) / 2.0, 0.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_resizable(false)
            .with_taskbar(false)
            // Start hidden: the first frame applies WS_EX_TOOLWINDOW
            // BEFORE the window is ever shown, so Windows never
            // creates a taskbar button for it (v5 applied the style
            // after the window was already visible, and the button
            // stayed on the user's PC).
            .with_visible(false),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Tiny Notch",
        options,
        Box::new(|cc| {
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = egui::Color32::TRANSPARENT;
            visuals.window_fill = egui::Color32::TRANSPARENT;
            cc.egui_ctx.set_visuals(visuals);
            // user-select: none — nothing in the notch is text-
            // selectable (v8 feedback: everything could be selected
            // with the mouse, with an I-beam over labels).
            // all_styles_mut, not style_mut: style_mut only edits
            // the CURRENT theme's style, and at creation time that
            // may not be the theme the first frame uses (v8-v10
            // bug: text stayed selectable on every page).
            cc.egui_ctx.all_styles_mut(|style| {
                style.interaction.selectable_labels = false;
                style.interaction.multi_widget_text_select = false;
                // One hover/toggle animation speed everywhere
                // (Stage 1 UI polish): animate_bool defaults
                // felt inconsistent across components.
                style.animation_time = 0.12;
            });
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            // Anti-aliased edges everywhere (v15 revision: corners
            // looked pixelated/"مكسلة"). Feathering on, 1 physical
            // pixel, so rounded rects/cards/buttons/nav all get
            // smooth edges at any DPI.
            cc.egui_ctx.tessellation_options_mut(|o| {
                o.feathering = true;
                o.feathering_size_in_pixels = 1.0;
            });
            fonts::install(&cc.egui_ctx);
            // Context clone lets worker-channel forwarders and
            // the cursor watcher wake the UI on real events,
            // so collapsed idle need not repaint to poll.
            Ok(Box::new(app::NotchApp::new(cc.egui_ctx.clone())))
        }),
    );
    // Config is flushed in NotchApp::on_exit / tray Quit
    // (audit R-5); this only records that the event loop
    // actually returned instead of the process vanishing.
    log::info("Tiny Notch exiting");
    result
}
