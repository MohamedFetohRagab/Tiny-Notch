use crate::theme;
use eframe::egui;

/// Pen page: original compact design (kept as-is per user) —
/// pen icon above, one "Start drawing" button, hint below.
/// v16 fix is ONLY the button text crispness: the label is laid
/// out as a galley at an integer font size and painted snapped
/// to the physical pixel grid (no fractional position, no scale
/// animation), so it no longer renders pixelated/blurry.
pub fn page_ui(ui: &mut egui::Ui, accent: egui::Color32) {
    ui.vertical_centered(|ui| {
        ui.add_space(18.0);
        // Original icon above the button, unchanged.
        let (rect, _) = ui.allocate_exact_size(egui::vec2(52.0, 52.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(rect.center(), 26.0, accent.gamma_multiply(0.16));
        crate::icons::draw(ui.painter(), rect.center(), crate::icons::PEN, 25.0, accent);
        ui.add_space(14.0);

        let (rect, resp) = ui.allocate_exact_size(egui::vec2(190.0, 44.0), egui::Sense::click());
        let resp = theme::pointer(resp);
        // Snap the button rect to the physical pixel grid.
        let ppp = ui.ctx().pixels_per_point();
        let snap = |v: f32| (v * ppp).round() / ppp;
        let rect = egui::Rect::from_min_max(
            egui::pos2(snap(rect.min.x), snap(rect.min.y)),
            egui::pos2(snap(rect.max.x), snap(rect.max.y)),
        );
        let fill = if resp.hovered() {
            accent.gamma_multiply(1.08)
        } else {
            accent
        };
        ui.painter().rect_filled(rect, 14.0, fill);

        // Crisp label: integer font size, galley measured once,
        // painted at a pixel-snapped position (never scaled).
        let galley = ui.painter().layout_no_wrap(
            "Start drawing".to_owned(),
            egui::FontId::proportional(15.0),
            egui::Color32::WHITE,
        );
        let pos = egui::pos2(
            snap(rect.center().x - galley.size().x / 2.0),
            snap(rect.center().y - galley.size().y / 2.0),
        );
        ui.painter().galley(pos, galley, egui::Color32::WHITE);

        if resp.clicked() {
            crate::pen_overlay::open();
        }
        ui.add_space(10.0);
        theme::label(ui, theme::faint("Esc exits · right-drag erases"));
    });
}
