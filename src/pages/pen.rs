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
        ui.add_space(theme::SPACE_LG + 2.0);
        // Original icon above the button, unchanged.
        let (rect, _) = ui.allocate_exact_size(egui::vec2(52.0, 52.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(rect.center(), 26.0, accent.gamma_multiply(0.14));
        ui.painter().circle_stroke(
            rect.center(),
            25.5,
            egui::Stroke::new(theme::BORDER_W_THIN, accent.gamma_multiply(0.35)),
        );
        crate::icons::draw(ui.painter(), rect.center(), crate::icons::PEN, 25.0, accent);
        ui.add_space(theme::SPACE_MD + 2.0);

        let (rect, resp) = ui.allocate_exact_size(egui::vec2(190.0, 44.0), egui::Sense::click());
        let resp = theme::pointer(resp);
        // Snap the button rect to the physical pixel grid.
        let ppp = ui.ctx().pixels_per_point();
        let snap = |v: f32| (v * ppp).round() / ppp;
        let rect = egui::Rect::from_min_max(
            egui::pos2(snap(rect.min.x), snap(rect.min.y)),
            egui::pos2(snap(rect.max.x), snap(rect.max.y)),
        );
        let (hover, press) = theme::interaction(ui, &resp);
        let fill = accent.gamma_multiply(0.94 + hover * 0.10 - press * 0.06);
        // Soft shadow, then the filled surface with its rim.
        ui.painter().rect_filled(
            rect.translate(egui::vec2(0.0, 3.0)),
            theme::RADIUS_MEDIUM,
            egui::Color32::from_black_alpha(36),
        );
        theme::surface(ui.painter(), rect, theme::RADIUS_MEDIUM, fill, hover, press);
        theme::focus_ring(ui.painter(), rect, theme::RADIUS_MEDIUM, &resp, accent);

        // Crisp label: integer font size, galley measured once,
        // painted at a pixel-snapped position (never scaled).
        let galley = ui.painter().layout_no_wrap(
            "Start drawing".to_owned(),
            egui::FontId::proportional(15.0),
            theme::on_accent(accent),
        );
        let pos = egui::pos2(
            snap(rect.center().x - galley.size().x / 2.0),
            snap(rect.center().y - galley.size().y / 2.0),
        );
        ui.painter().galley(pos, galley, theme::on_accent(accent));

        if resp.clicked() {
            crate::pen_overlay::open();
        }
        ui.add_space(theme::SPACE_SM + 2.0);
        theme::label(ui, theme::faint("Esc exits · right-drag erases"));
    });
}
