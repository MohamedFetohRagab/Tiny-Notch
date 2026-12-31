use crate::config::Config;
use crate::icons;
use crate::theme;
use eframe::egui;

pub fn ui(ui: &mut egui::Ui, cfg: &mut Config, accent: egui::Color32) -> bool {
    let mut changed = false;
    egui::ScrollArea::vertical()
        .max_height(ui.available_height())
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width() - 8.0);

            theme::label(ui, theme::section("Pages"));
            ui.add_space(7.0);
            theme::card_frame().show(ui, |ui| {
                let rows = [
                    (icons::MUSIC, "Music", &mut cfg.show_music),
                    (icons::BELL, "Notifications", &mut cfg.show_notifications),
                    (icons::HEADPHONE, "Devices", &mut cfg.show_devices),
                    (icons::PEN, "Pen", &mut cfg.show_pen),
                    (icons::TIMER, "Timer", &mut cfg.show_timer),
                    (icons::DROP, "Water reminder", &mut cfg.show_water),
                    (icons::GRID, "Shortcuts", &mut cfg.show_shortcuts),
                    (icons::SAFE, "Shelf", &mut cfg.show_shelf),
                    (icons::CLIPBOARD, "Clipboard", &mut cfg.show_clipboard),
                    (icons::NOTE, "Notes", &mut cfg.show_notes),
                    (icons::CAMERA, "Camera", &mut cfg.show_camera),
                ];
                let last = rows.len() - 1;
                for (i, (glyph, label, flag)) in rows.into_iter().enumerate() {
                    ui.horizontal(|ui| {
                        icons::ui_icon(ui, glyph, theme::ICON_MD, accent);
                        ui.add_space(theme::SPACE_XS);
                        theme::label(ui, theme::body(label));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::toggle(ui, flag, accent) {
                                changed = true;
                            }
                        });
                    });
                    if i != last {
                        ui.add_space(7.0);
                        ui.separator();
                        ui.add_space(7.0);
                    }
                }
            });
            ui.add_space(theme::SPACE_MD);

            // Camera save folder (1 Jan 2027): picker +
            // current path; empty config = Pictures\\Brim.
            theme::label(ui, theme::section("Camera"));
            ui.add_space(7.0);
            theme::card_frame().show(ui, |ui| {
                theme::label(ui, theme::body("Save photos & videos to"));
                ui.add_space(4.0);
                let shown = crate::pages::camera::effective_folder(cfg);
                theme::label(ui, theme::faint(&shown));
                ui.add_space(7.0);
                ui.horizontal(|ui| {
                    if ui.button("Choose folder…").clicked() {
                        if let Some(path) = crate::win::pick_folder() {
                            cfg.camera_folder = path;
                            changed = true;
                        }
                    }
                    if !cfg.camera_folder.is_empty() && ui.button("Use default").clicked() {
                        cfg.camera_folder = String::new();
                        changed = true;
                    }
                });
            });
            ui.add_space(theme::SPACE_MD);

            theme::label(ui, theme::section("Appearance"));
            ui.add_space(7.0);
            theme::card_frame().show(ui, |ui| {
                theme::label(ui, theme::body("Style"));
                ui.add_space(7.0);
                ui.horizontal_wrapped(|ui| {
                    for (value, label, pal) in theme::STYLES {
                        let selected = cfg.style == *value;
                        let (rect, resp) =
                            ui.allocate_exact_size(egui::vec2(112.0, 32.0), egui::Sense::click());
                        let resp = theme::pointer(resp);
                        let (hover, press) = theme::interaction(ui, &resp);
                        let bg = egui::Color32::from_rgba_unmultiplied(
                            pal.bg.0, pal.bg.1, pal.bg.2, 255,
                        );
                        let draw_rect = rect.shrink(press * 0.5);
                        ui.painter().rect_filled(draw_rect, 15.0, bg);
                        ui.painter().rect_stroke(
                            draw_rect,
                            15.0,
                            egui::Stroke::new(
                                if selected { 2.0_f32 } else { 1.0_f32 },
                                if selected {
                                    accent
                                } else {
                                    theme::border().lerp_to_gamma(theme::highlight(), hover)
                                },
                            ),
                            egui::StrokeKind::Inside,
                        );
                        theme::focus_ring(ui.painter(), rect, 15.0, &resp, accent);
                        let dot = egui::Color32::from_rgb(pal.accent.0, pal.accent.1, pal.accent.2);
                        ui.painter().circle_filled(
                            egui::pos2(rect.min.x + 15.0, rect.center().y),
                            6.0,
                            dot,
                        );
                        let fg = egui::Color32::from_rgba_unmultiplied(
                            pal.text.0, pal.text.1, pal.text.2, 255,
                        );
                        ui.painter().text(
                            egui::pos2(rect.min.x + 27.0, rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            *label,
                            egui::FontId::proportional(theme::TYPE_CAPTION),
                            fg,
                        );
                        if resp.clicked() && !selected {
                            cfg.style = value.to_string();
                            theme::set_style(value);
                            changed = true;
                        }
                    }
                });
                ui.add_space(3.0);
                theme::label(ui, theme::faint("Tinted follows the album art."));
                ui.add_space(10.0);
                // v19 accent picker (back by request): swatches
                // override the style accent on every style.
                theme::label(ui, theme::body("Accent color"));
                ui.add_space(7.0);
                ui.horizontal_wrapped(|ui| {
                    // "Style" = follow the selected style's accent.
                    let style_selected = !cfg.accent_explicit;
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(58.0, 30.0), egui::Sense::click());
                    let resp = theme::pointer(resp).on_hover_text("Use the style's accent");
                    let (hover, press) = theme::interaction(ui, &resp);
                    theme::surface(
                        ui.painter(),
                        rect,
                        15.0,
                        theme::card_hover().gamma_multiply(0.55 + hover * 0.45),
                        hover,
                        press,
                    );
                    if style_selected {
                        ui.painter().rect_stroke(
                            rect.shrink(press * 0.5),
                            15.0,
                            egui::Stroke::new(2.0_f32, accent),
                            egui::StrokeKind::Inside,
                        );
                    }
                    theme::focus_ring(ui.painter(), rect, 15.0, &resp, accent);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "Style",
                        egui::FontId::proportional(theme::TYPE_CAPTION),
                        theme::text(),
                    );
                    if resp.clicked() && cfg.accent_explicit {
                        cfg.accent_explicit = false;
                        changed = true;
                    }
                    for (name, rgb) in theme::ACCENTS {
                        let selected = cfg.accent_explicit && cfg.accent == [rgb.0, rgb.1, rgb.2];
                        let (rect, resp) =
                            ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
                        let resp = theme::pointer(resp).on_hover_text(*name);
                        let (hover, press) = theme::interaction(ui, &resp);
                        let col = egui::Color32::from_rgb(rgb.0, rgb.1, rgb.2);
                        ui.painter().circle_filled(
                            rect.center(),
                            12.0 + hover * 0.8 - press * 0.8,
                            col,
                        );
                        ui.painter().circle_stroke(
                            rect.center(),
                            12.0 + hover * 0.8 - press * 0.8,
                            egui::Stroke::new(theme::BORDER_W_THIN, theme::border()),
                        );
                        if selected {
                            ui.painter().circle_stroke(
                                rect.center(),
                                14.5,
                                egui::Stroke::new(2.0_f32, theme::text()),
                            );
                        } else if hover > 0.01 {
                            ui.painter().circle_stroke(
                                rect.center(),
                                14.5,
                                egui::Stroke::new(
                                    1.0_f32,
                                    theme::highlight().gamma_multiply(hover),
                                ),
                            );
                        }
                        if resp.has_focus() {
                            ui.painter().circle_stroke(
                                rect.center(),
                                14.5,
                                egui::Stroke::new(1.5_f32, accent),
                            );
                        }
                        if resp.clicked() && !selected {
                            cfg.accent = [rgb.0, rgb.1, rgb.2];
                            cfg.accent_explicit = true;
                            changed = true;
                        }
                    }
                });
                ui.add_space(10.0);
                // v19 idle/sleep GIF upload.
                theme::label(ui, theme::body("Idle GIF"));
                ui.add_space(3.0);
                theme::label(
                    ui,
                    theme::faint(if cfg.idle_gif_name.is_empty() {
                        "When idle, the default mascot shows. Upload a GIF and it plays instead."
                    } else {
                        "Your GIF plays in the pill when idle."
                    }),
                );
                ui.add_space(7.0);
                ui.horizontal(|ui| {
                    if pill_button(
                        ui,
                        if cfg.idle_gif_name.is_empty() {
                            "Upload GIF…"
                        } else {
                            "Change GIF…"
                        },
                        accent,
                    ) {
                        if let Some(path) = crate::win::pick_gif() {
                            match crate::idle_gif::store_idle_gif(std::path::Path::new(&path)) {
                                Ok(name) => {
                                    cfg.idle_gif_name = name;
                                    cfg.idle_gif_version += 1;
                                    changed = true;
                                }
                                Err(e) => {
                                    ui.memory_mut(|m| {
                                        m.data.insert_temp(egui::Id::new("tiny-gif-error"), e)
                                    });
                                }
                            }
                        }
                    }
                    if !cfg.idle_gif_name.is_empty() {
                        ui.add_space(theme::SPACE_SM);
                        if pill_button(ui, "Remove", accent) {
                            crate::idle_gif::remove_idle_gif(&cfg.idle_gif_name);
                            cfg.idle_gif_name.clear();
                            cfg.idle_gif_version += 1;
                            changed = true;
                        }
                    }
                });
                if let Some(err) =
                    ui.memory(|m| m.data.get_temp::<String>(egui::Id::new("tiny-gif-error")))
                {
                    ui.add_space(5.0);
                    theme::label(
                        ui,
                        egui::RichText::new(err)
                            .size(theme::TYPE_CAPTION)
                            .color(theme::danger_soft()),
                    );
                }
                ui.add_space(7.0);
                if slider_row(
                    ui,
                    accent,
                    "Width",
                    &mut cfg.expanded_width,
                    360.0..=560.0,
                    " px",
                ) {
                    changed = true;
                }
                ui.add_space(7.0);
                if slider_row(
                    ui,
                    accent,
                    "Height",
                    &mut cfg.expanded_height,
                    200.0..=400.0,
                    " px",
                ) {
                    changed = true;
                }
            });
            ui.add_space(theme::SPACE_MD);

            theme::label(ui, theme::section("Clock"));
            ui.add_space(7.0);
            theme::card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    icons::ui_icon(ui, icons::CLOCK, theme::ICON_MD, accent);
                    ui.add_space(theme::SPACE_XS);
                    theme::label(ui, theme::body("Time format"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for (value, label) in
                            [("24h", "24h"), ("12h", "12h"), ("windows", "Windows")]
                        {
                            let selected = cfg.clock_format == value;
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(if value == "windows" { 72.0 } else { 44.0 }, 26.0),
                                egui::Sense::click(),
                            );
                            let resp = theme::pointer(resp);
                            let (hover, press) = theme::interaction(ui, &resp);
                            theme::surface(
                                ui.painter(),
                                rect,
                                13.0,
                                if selected {
                                    accent.gamma_multiply(0.24 + hover * 0.07)
                                } else {
                                    theme::card_hover().gamma_multiply(0.45 + hover * 0.55)
                                },
                                hover,
                                press,
                            );
                            if selected {
                                ui.painter().rect_stroke(
                                    rect.shrink(press * 0.5),
                                    13.0,
                                    egui::Stroke::new(theme::BORDER_W, accent.gamma_multiply(0.55)),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            theme::focus_ring(ui.painter(), rect, 13.0, &resp, accent);
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                label,
                                egui::FontId::proportional(theme::TYPE_DIM),
                                if selected {
                                    accent
                                } else {
                                    theme::text_dim().lerp_to_gamma(theme::text(), hover)
                                },
                            );
                            if resp.clicked() && !selected {
                                cfg.clock_format = value.to_string();
                                changed = true;
                            }
                            ui.add_space(theme::SPACE_XS);
                        }
                    });
                });
            });
            ui.add_space(theme::SPACE_MD);

            theme::label(ui, theme::section("Behavior"));
            ui.add_space(7.0);
            theme::card_frame().show(ui, |ui| {
                icon_row(ui, icons::SNOOZE, accent, "Auto-hide when idle", |ui| {
                    if theme::toggle(ui, &mut cfg.auto_hide, accent) {
                        cfg.auto_hide_explicit = true;
                        changed = true;
                    }
                });
                if cfg.auto_hide {
                    ui.add_space(7.0);
                    if slider_row(
                        ui,
                        accent,
                        "Hide after",
                        &mut cfg.auto_hide_delay_secs,
                        2.0..=30.0,
                        " s",
                    ) {
                        changed = true;
                    }
                }
                ui.add_space(7.0);
                ui.separator();
                ui.add_space(7.0);
                if slider_row(
                    ui,
                    accent,
                    "Notification peek",
                    &mut cfg.notification_peek_secs,
                    0.5..=5.0,
                    " s",
                ) {
                    changed = true;
                }
                ui.add_space(7.0);
                icon_row(
                    ui,
                    icons::LIGHTNING,
                    accent,
                    "Battery / charging peek",
                    |ui| {
                        if theme::toggle(ui, &mut cfg.battery_peek, accent) {
                            changed = true;
                        }
                    },
                );
                ui.add_space(7.0);
                ui.separator();
                ui.add_space(7.0);
                icon_row(
                    ui,
                    icons::BELL,
                    accent,
                    "Hide message text in pop-ups",
                    |ui| {
                        if theme::toggle(ui, &mut cfg.private_notifications, accent) {
                            changed = true;
                        }
                    },
                );
                ui.add_space(7.0);
                icon_row(ui, icons::MIC, accent, "Mic-in-use indicator", |ui| {
                    if theme::toggle(ui, &mut cfg.mic_indicator, accent) {
                        changed = true;
                    }
                });
                ui.add_space(7.0);
                ui.separator();
                ui.add_space(7.0);
                icon_row(ui, icons::SETTINGS, accent, "Start with Windows", |ui| {
                    if theme::toggle(ui, &mut cfg.start_with_windows, accent) {
                        changed = true;
                        crate::win::set_start_with_windows(cfg.start_with_windows);
                    }
                });
            });
            ui.add_space(10.0);
            theme::label(
                ui,
                theme::faint(&format!(
                    "Brim {} · Settings: {}",
                    env!("CARGO_PKG_VERSION"),
                    crate::config::config_path().display()
                )),
            );
            ui.add_space(theme::SPACE_XS);
        });
    if changed {
        cfg.clamp();
    }
    changed
}

fn slider_row(
    ui: &mut egui::Ui,
    accent: egui::Color32,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        theme::label(ui, theme::body(label));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let shown = if suffix == " s" {
                format!("{value:.1}{suffix}")
            } else {
                format!("{}{suffix}", value.round() as i64)
            };
            theme::label(ui, theme::dim(&shown));
            if theme::slider(ui, value, range, accent).changed() {
                changed = true;
            }
        });
    });
    changed
}

fn icon_row(
    ui: &mut egui::Ui,
    glyph: crate::icons::Icon,
    accent: egui::Color32,
    label: &str,
    add: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        icons::ui_icon(ui, glyph, theme::ICON_MD, accent);
        ui.add_space(theme::SPACE_XS);
        theme::label(ui, theme::body(label));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            add(ui);
        });
    });
}

fn pill_button(ui: &mut egui::Ui, label: &str, accent: egui::Color32) -> bool {
    let w = 28.0 + label.chars().count() as f32 * 7.0;
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(w, theme::CONTROL_H), egui::Sense::click());
    let resp = theme::pointer(resp);
    let (hover, press) = theme::interaction(ui, &resp);
    theme::surface(
        ui.painter(),
        rect,
        15.0,
        accent.gamma_multiply(0.20 + hover * 0.16),
        hover,
        press,
    );
    theme::focus_ring(ui.painter(), rect, 15.0, &resp, accent);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(theme::TYPE_LABEL),
        theme::text(),
    );
    resp.clicked()
}
