use crate::theme;
use eframe::egui;

/// Pen page: original compact design (kept as-is per user) —
/// pen icon above, "Start drawing" button, hint below.
/// 31 Dec 2026: the magnifier lens lives as an icon in the
/// pen toolbar column itself (user: add it in the pen column,
/// not as a full page/feature on its own), so this page keeps
/// only the one original button.
/// Button text stays crisp: labels are laid out as galleys
/// at an integer font size and painted snapped to the
/// physical pixel grid (v16 fix, no fractional position).
pub fn page_ui(ui: &mut egui::Ui, accent: egui::Color32) {
    ui.vertical_centered(|ui| {
        ui.add_space(theme::SPACE_LG + 2.0);
        // Original icon above the buttons, unchanged.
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

        if tool_button(ui, accent, crate::icons::PEN, "Start drawing", 176.0, true) {
            crate::pen_overlay::open();
        }
        ui.add_space(theme::SPACE_SM + 2.0);
        theme::label(
            ui,
            theme::faint(
                "Esc or middle-click exits · right-drag erases · magnifier in the side column",
            ),
        );
    });
}

/// The Start drawing button: filled accent, original design.
fn tool_button(
    ui: &mut egui::Ui,
    accent: egui::Color32,
    icon: crate::icons::Icon,
    label: &str,
    width: f32,
    primary: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 44.0), egui::Sense::click());
    let resp = theme::pointer(resp);
    // Snap the button rect to the physical pixel grid.
    let ppp = ui.ctx().pixels_per_point();
    let snap = |v: f32| (v * ppp).round() / ppp;
    let rect = egui::Rect::from_min_max(
        egui::pos2(snap(rect.min.x), snap(rect.min.y)),
        egui::pos2(snap(rect.max.x), snap(rect.max.y)),
    );
    let (hover, press) = theme::interaction(ui, &resp);
    let fill = if primary {
        accent.gamma_multiply(0.94 + hover * 0.10 - press * 0.06)
    } else {
        theme::card().lerp_to_gamma(theme::card_hover(), hover)
    };
    // Soft shadow, then the filled surface with its rim.
    ui.painter().rect_filled(
        rect.translate(egui::vec2(0.0, 3.0)),
        theme::RADIUS_MEDIUM,
        egui::Color32::from_black_alpha(36),
    );
    theme::surface(ui.painter(), rect, theme::RADIUS_MEDIUM, fill, hover, press);
    theme::focus_ring(ui.painter(), rect, theme::RADIUS_MEDIUM, &resp, accent);

    let fg = if primary {
        theme::on_accent(accent)
    } else {
        theme::text()
    };
    // Crisp label: integer font size, galley measured once,
    // painted at a pixel-snapped position (never scaled).
    // Icon + label group centered together.
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), egui::FontId::proportional(15.0), fg);
    let group_w = 18.0 + 7.0 + galley.size().x;
    let start_x = rect.center().x - group_w / 2.0;
    crate::icons::draw(
        ui.painter(),
        egui::pos2(start_x + 9.0, rect.center().y),
        icon,
        18.0,
        if primary { fg } else { accent },
    );
    let pos = egui::pos2(
        snap(start_x + 25.0),
        snap(rect.center().y - galley.size().y / 2.0),
    );
    ui.painter().galley(pos, galley, fg);
    resp.clicked()
}
