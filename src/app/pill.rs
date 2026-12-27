//! Pill outline/shoulder mesh drawing (Stage 2 extraction from app.rs).
use crate::theme;
use eframe::egui;

/// Shoulder width: Notchi's 0.7 x corner radius.
pub(super) fn shoulder_w(radius: f32) -> f32 {
    (radius * 0.7).max(0.0)
}

/// Pill outline including concave shoulders, clockwise from the
/// left shoulder tip. One continuous contour: top edge, right
/// concave shoulder curve, right side, bottom rounded corners,
/// left side, left concave shoulder curve back to the tip.
fn pill_outline(rect: egui::Rect, radius: f32, shoulder: f32) -> Vec<egui::Pos2> {
    let r = radius.min(rect.height() / 2.0).max(0.0);
    let s = shoulder.min(rect.height()).max(0.0);
    let (l, rr, t, b) = (rect.min.x, rect.max.x, rect.min.y, rect.max.y);
    let mut pts = vec![egui::pos2(l - s, t), egui::pos2(rr + s, t)];
    // Right concave shoulder: tip -> right side.
    for i in 1..=36 {
        let ang = (i as f32 / 36.0) * std::f32::consts::FRAC_PI_2;
        pts.push(egui::pos2(
            rr + s * (1.0 - ang.sin()),
            t + s * (1.0 - ang.cos()),
        ));
    }
    pts.push(egui::pos2(rr, b - r));
    for i in 1..=36 {
        let ang = (i as f32 / 36.0) * std::f32::consts::FRAC_PI_2;
        pts.push(egui::pos2(rr - r + r * ang.cos(), b - r + r * ang.sin()));
    }
    pts.push(egui::pos2(l + r, b));
    for i in 1..=36 {
        let ang = std::f32::consts::FRAC_PI_2 + (i as f32 / 36.0) * std::f32::consts::FRAC_PI_2;
        pts.push(egui::pos2(l + r + r * ang.cos(), b - r + r * ang.sin()));
    }
    pts.push(egui::pos2(l, t + s));
    // Left concave shoulder: left side -> tip.
    for i in 1..=36 {
        let ang = std::f32::consts::FRAC_PI_2 - (i as f32 / 36.0) * std::f32::consts::FRAC_PI_2;
        pts.push(egui::pos2(
            l - s * (1.0 - ang.sin()),
            t + s * (1.0 - ang.cos()),
        ));
    }
    pts
}

/// Draw the pill as ONE filled mesh (fan triangulation of the
/// outline, identical fill color everywhere) plus a border
/// polyline that follows only the OUTER contour below the top
/// edge. No separate shoulder shapes and no stroke segment
/// across the shoulder/body junction — that junction stroke
/// (plus the region edge) was the visible seam line in v10.
/// Geometry check: fill is a single mesh, border points are
/// exactly the outline points from right tip around the bottom
/// to left tip, so no line can appear between shoulder and body.
pub(super) fn draw_pill(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: f32,
    shoulder: f32,
    art_tint: Option<egui::Color32>,
) {
    let outline = pill_outline(rect, radius, shoulder);
    let fill = theme::bg();
    // v21 Glass: vertical gradient tinted by the album colour
    // (darkened), like the wyspa screenshot where the island
    // takes the cover's warm colour. Other styles stay solid:
    // every vertex gets the same fill.
    let vertex_color = |pt: egui::Pos2| -> egui::Color32 {
        if theme::is_glass() {
            if let Some(tint) = art_tint {
                let t = ((pt.y - rect.min.y) / rect.height().max(1.0)).clamp(0.0, 1.0);
                let mix = 0.42 * (1.0 - t * 0.72);
                let l = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * mix).round() as u8;
                return egui::Color32::from_rgba_unmultiplied(
                    l(fill.r(), tint.r()),
                    l(fill.g(), tint.g()),
                    l(fill.b(), tint.b()),
                    fill.a(),
                );
            }
        }
        fill
    };
    let mut mesh = egui::Mesh::default();
    // Fan center safely inside the body.
    let center = egui::pos2(rect.center().x, rect.min.y + rect.height() * 0.45);
    mesh.colored_vertex(center, vertex_color(center));
    for pt in &outline {
        mesh.colored_vertex(*pt, vertex_color(*pt));
    }
    let n = outline.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
    // Anti-aliased edge: a feathered stroke in the fill color
    // along the exact outline smooths the mesh boundary (raw
    // mesh edges stair-step — the pixelated corners). The
    // window region is outset by 2px (win.rs) so this fringe
    // is not clipped away by the aliased region shape.
    let mut edge = outline.clone();
    edge.push(outline[0]);
    painter.add(egui::Shape::line(edge, egui::Stroke::new(1.4_f32, fill)));
    // Border: outline from right shoulder tip, around sides and
    // bottom, to left shoulder tip. Skips the top edge (flush
    // with the screen) and never crosses the junction.
    let inset_outline = pill_outline(rect.shrink(0.5), radius, shoulder);
    let border_pts: Vec<egui::Pos2> = inset_outline[1..].to_vec();
    let rim = if theme::is_glass() || theme::is_acrylic() {
        theme::highlight()
    } else {
        theme::border()
    };
    painter.add(egui::Shape::line(
        border_pts,
        egui::Stroke::new(theme::BORDER_W, rim),
    ));
}
