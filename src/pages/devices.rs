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
                theme::card_frame()
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(40.0, 40.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(rect, 12.0, accent.gamma_multiply(0.18));
                            icons::draw(ui.painter(), rect.center(), icons::HEADPHONE, 20.0, accent);
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                theme::label(ui, egui::RichText::new(&d.name).size(15.0).strong());
                                ui.horizontal(|ui| {
                                    icons::ui_icon(ui, icons::BLUETOOTH, 13.0, theme::text_faint());
                                    theme::label(ui, theme::faint(&d.kind));
                                });
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| match d.battery {
                                    Some(pct) => {
                                        theme::label(ui, 
                                            egui::RichText::new(format!("{pct}%"))
                                                .size(16.0)
                                                .strong()
                                                .color(if pct <= 20 {
                                                    egui::Color32::from_rgb(248, 113, 113)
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
                                            theme::card_hover(),
                                        );
                                        let mut fill = rect;
                                        fill.set_width(rect.width() * pct as f32 / 100.0);
                                        ui.painter().rect_filled(fill, 5.0, accent);
                                    }
                                    None => {
                                        theme::label(ui, 
                                            egui::RichText::new("battery not reported")
                                                .size(11.0)
                                                .weak(),
                                        );
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(6.0);
            }
        });
}
