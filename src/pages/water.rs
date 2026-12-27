use crate::config::Config;
use crate::icons;
use crate::theme;
use eframe::egui;
use std::time::{Duration, Instant};

pub struct WaterState {
    pub next_due: Instant,
}

impl WaterState {
    pub fn new(cfg: &Config) -> Self {
        Self {
            next_due: Instant::now()
                + Duration::from_secs(cfg.water_interval_minutes.max(1) as u64 * 60),
        }
    }
    pub fn reset(&mut self, cfg: &Config) {
        self.next_due =
            Instant::now() + Duration::from_secs(cfg.water_interval_minutes.max(1) as u64 * 60);
    }
    pub fn snooze(&mut self, minutes: u64) {
        self.next_due = Instant::now() + Duration::from_secs(minutes * 60);
    }
}

/// Scrollable page: content taller than the expanded notch (or a
/// smaller user-chosen height) scrolls instead of being cut off.
pub fn ui(
    ui: &mut egui::Ui,
    cfg: &mut Config,
    water: &mut WaterState,
    accent: egui::Color32,
) -> bool {
    let mut changed = false;
    egui::ScrollArea::vertical()
        .max_height(ui.available_height())
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);
            ui.vertical_centered(|ui| {
                ui.add_space(theme::SPACE_SM - 2.0);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(52.0, 52.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(rect.center(), 26.0, accent.gamma_multiply(0.14));
                ui.painter().circle_stroke(
                    rect.center(),
                    25.5,
                    egui::Stroke::new(theme::BORDER_W_THIN, accent.gamma_multiply(0.35)),
                );
                icons::draw(ui.painter(), rect.center(), icons::DROP, 25.0, accent);
                ui.add_space(theme::SPACE_SM - 2.0);
                theme::label(
                    ui,
                    egui::RichText::new("Drink water".to_string())
                        .size(20.0)
                        .strong()
                        .color(theme::text()),
                );
                ui.add_space(theme::SPACE_SM + 2.0);
                theme::card_frame().show(ui, |ui| {
                    ui.set_width(300.0);
                    theme::row(ui, "Reminder", |ui| {
                        if theme::toggle(ui, &mut cfg.water_enabled, accent) {
                            changed = true;
                            water.reset(cfg);
                        }
                    });
                    ui.add_space(theme::SPACE_SM + 2.0);
                    ui.horizontal(|ui| {
                        ui.set_min_height(28.0);
                        theme::label(ui, theme::body("Every"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            theme::label(
                                ui,
                                theme::dim(&format!("{} min", cfg.water_interval_minutes)),
                            );
                            if theme::slider(ui, &mut cfg.water_interval_minutes, 5..=180, accent)
                                .changed()
                            {
                                changed = true;
                                water.reset(cfg);
                            }
                        });
                    });
                });
                if cfg.water_enabled {
                    let left = water
                        .next_due
                        .saturating_duration_since(Instant::now())
                        .as_secs();
                    ui.add_space(theme::SPACE_SM);
                    ui.horizontal(|ui| {
                        let total = 150.0;
                        ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                        icons::ui_icon(ui, icons::CLOCK, theme::ICON_SM, theme::text_faint());
                        theme::label(
                            ui,
                            theme::dim(&format!("Next reminder in {}:{:02}", left / 60, left % 60)),
                        );
                    });
                }
                ui.add_space(theme::SPACE_MD);
                ui.horizontal(|ui| {
                    let total = 120.0 + 120.0 + 10.0;
                    ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                    // Drink button (all-English page, v18).
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(120.0, 40.0), egui::Sense::click());
                    let resp = theme::pointer(resp);
                    let (hover, press) = theme::interaction(ui, &resp);
                    theme::surface(
                        ui.painter(),
                        rect,
                        20.0,
                        accent.gamma_multiply(0.94 + hover * 0.10 - press * 0.06),
                        hover,
                        press,
                    );
                    theme::focus_ring(ui.painter(), rect, 20.0, &resp, accent);
                    icons::draw(
                        ui.painter(),
                        egui::pos2(rect.min.x + 26.0, rect.center().y),
                        icons::CHECK,
                        15.0,
                        theme::on_accent(accent),
                    );
                    ui.painter().text(
                        egui::pos2(rect.center().x + 10.0, rect.center().y),
                        egui::Align2::CENTER_CENTER,
                        "Drink",
                        egui::FontId::proportional(15.0),
                        theme::on_accent(accent),
                    );
                    if resp.clicked() {
                        water.reset(cfg);
                    }
                    ui.add_space(theme::SPACE_SM + 2.0);
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(120.0, 40.0), egui::Sense::click());
                    let resp = theme::pointer(resp);
                    let (hover, press) = theme::interaction(ui, &resp);
                    theme::surface(
                        ui.painter(),
                        rect,
                        20.0,
                        theme::card_hover().gamma_multiply(0.65 + hover * 0.55),
                        hover,
                        press,
                    );
                    theme::focus_ring(ui.painter(), rect, 20.0, &resp, accent);
                    icons::draw(
                        ui.painter(),
                        egui::pos2(rect.min.x + 24.0, rect.center().y),
                        icons::SNOOZE,
                        14.0,
                        theme::text(),
                    );
                    ui.painter().text(
                        egui::pos2(rect.center().x + 12.0, rect.center().y),
                        egui::Align2::CENTER_CENTER,
                        "Snooze 5m",
                        egui::FontId::proportional(13.5),
                        theme::text(),
                    );
                    if resp.clicked() {
                        water.snooze(5);
                    }
                });
                ui.add_space(theme::SPACE_SM - 2.0);
            });
        });
    changed
}
