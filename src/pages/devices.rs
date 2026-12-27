use crate::icons;
use crate::state::DeviceItem;
use crate::theme;
use eframe::egui;

pub fn ui(ui: &mut egui::Ui, devices: &[DeviceItem], accent: egui::Color32) {
    if devices.is_empty() {
        theme::empty_state(
            ui,
            icons::HEADPHONE,
            "No connected Bluetooth devices",
            "Connect headphones or another device and it will show here",
            accent,
        );
        return;
    }
    egui::ScrollArea::vertical()
        .max_height(ui.available_height())
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);
            for d in devices {
                theme::card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::hover());
                        theme::surface(
                            ui.painter(),
                            rect,
                            theme::RADIUS_MEDIUM - 2.0,
                            accent.gamma_multiply(0.16),
                            0.0,
                            0.0,
                        );
                        icons::draw(ui.painter(), rect.center(), icons::HEADPHONE, 20.0, accent);
                        ui.add_space(theme::SPACE_XS);
                        ui.vertical(|ui| {
                            theme::one_line(
                                ui,
                                egui::RichText::new(crate::arabic::shape(&d.name))
                                    .size(15.0)
                                    .strong()
                                    .color(theme::text()),
                                190.0,
                            );
                            ui.horizontal(|ui| {
                                icons::ui_icon(
                                    ui,
                                    icons::BLUETOOTH,
                                    theme::ICON_SM - 1.0,
                                    theme::text_faint(),
                                );
                                theme::label(ui, theme::faint(&d.kind));
                            });
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            match d.battery {
                                Some(pct) => {
                                    theme::label(
                                        ui,
                                        egui::RichText::new(format!("{pct}%"))
                                            .size(16.0)
                                            .strong()
                                            .color(if pct <= 20 {
                                                theme::danger_soft()
                                            } else {
                                                accent
                                            }),
                                    );
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::vec2(64.0, 10.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        rect,
                                        5.0,
                                        theme::text_faint().gamma_multiply(0.35),
                                    );
                                    let mut fill = rect;
                                    fill.set_width((rect.width() * pct as f32 / 100.0).max(10.0));
                                    ui.painter().rect_filled(
                                        fill,
                                        5.0,
                                        if pct <= 20 {
                                            theme::danger_soft()
                                        } else {
                                            accent
                                        },
                                    );
                                }
                                None => {
                                    theme::label(
                                        ui,
                                        egui::RichText::new("battery not reported")
                                            .size(theme::TYPE_FAINT)
                                            .color(theme::text_faint()),
                                    );
                                }
                            }
                        });
                    });
                });
                ui.add_space(theme::SPACE_SM - 2.0);
            }
        });
}
