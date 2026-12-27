use crate::icons;
use crate::state::{NotifCmd, NotifState};
use crate::theme;
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Sender;

/// Notification cards (v17, redesigned from scratch at the
/// user's request): real app icon (NO app-name text — the icon
/// already says which app), message title on one line, a small
/// ONE-line preview under it (ellipsis — never wraps, so the
/// icon/title alignment stays clean), trash far right aligned
/// with the title row (hover turns it red) with the sent time
/// under the trash. Compact. Clear All pill at the top.
pub fn ui(
    ui: &mut egui::Ui,
    state: &mut NotifState,
    cmd: &Sender<NotifCmd>,
    accent: egui::Color32,
    icon_tex: &HashMap<String, egui::TextureHandle>,
    dismissed: &mut HashSet<u32>,
) {
    if state.access_checked && !state.access_allowed {
        theme::empty_state(
            ui,
            icons::BELL,
            "Notification access is off",
            "Windows Settings > Privacy & security > Notifications: allow apps to access your notifications, then restart Tiny Notch.",
            accent,
        );
        return;
    }
    // Header: title + count, Clear All pill top-right.
    ui.horizontal(|ui| {
        icons::ui_icon(ui, icons::BELL, theme::ICON_LG - 1.0, accent);
        ui.add_space(theme::SPACE_XS / 2.0);
        theme::label(ui, theme::title("Notifications"));
        if !state.items.is_empty() {
            theme::label(ui, theme::dim(&format!("· {}", state.items.len())));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !state.items.is_empty() {
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(96.0, 28.0), egui::Sense::click());
                let resp = theme::pointer(resp);
                let (hover, press) = theme::interaction(ui, &resp);
                // Soft pill: quiet at rest, only warms up on
                // hover — the trash glyph stays small and dim so
                // it doesn't shout (v17 fix).
                theme::surface(
                    ui.painter(),
                    rect,
                    theme::RADIUS_MEDIUM,
                    theme::card_hover().gamma_multiply(0.35 + hover * 0.5),
                    hover,
                    press,
                );
                if hover > 0.01 {
                    ui.painter().rect_filled(
                        rect.shrink(press * 0.5),
                        theme::RADIUS_MEDIUM,
                        theme::danger().gamma_multiply(0.10 * hover),
                    );
                }
                theme::focus_ring(ui.painter(), rect, theme::RADIUS_MEDIUM, &resp, accent);
                let trash_col = theme::text_faint().lerp_to_gamma(theme::danger_soft(), hover);
                icons::draw(
                    ui.painter(),
                    egui::pos2(rect.min.x + 18.0, rect.center().y),
                    icons::TRASH,
                    11.5,
                    trash_col,
                );
                ui.painter().text(
                    egui::pos2(rect.min.x + 29.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "Clear All",
                    egui::FontId::proportional(theme::TYPE_LABEL),
                    theme::text_dim().lerp_to_gamma(theme::text(), hover),
                );
                if resp.clicked() {
                    // Optimistic: clear the notch instantly, remove
                    // from Windows Action Center in the background,
                    // and suppress any in-flight poll that still
                    // contains these ids (two-way sync).
                    for item in &state.items {
                        dismissed.insert(item.id);
                    }
                    state.items.clear();
                    let _ = cmd.send(NotifCmd::ClearAll);
                }
            }
        });
    });
    ui.add_space(theme::SPACE_SM - 2.0);
    if state.items.is_empty() {
        theme::empty_state(
            ui,
            icons::CHECK,
            "All clear",
            "No notifications right now",
            accent,
        );
        return;
    }
    egui::ScrollArea::vertical()
        .max_height(ui.available_height())
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);
            let mut dismiss_id: Option<u32> = None;
            let mut open_item: Option<(String, String)> = None;
            for item in &state.items {
                let card_start = ui.cursor().min;
                let mut trash_rect = egui::Rect::NOTHING;
                // Compact frame: tighter padding + smaller radius
                // than the generic card (v17).
                // Hover amount is animated after the overlay
                // interact below; reading it here uses last
                // frame's value, which is exactly the easing.
                let card_hover: f32 = ui
                    .memory(|m| m.data.get_temp(ui.id().with(("notif-hover-v", item.id))))
                    .unwrap_or(0.0);
                egui::Frame::new()
                    .fill(theme::card().lerp_to_gamma(theme::card_hover(), card_hover))
                    .stroke(egui::Stroke::new(
                        theme::BORDER_W,
                        theme::border().lerp_to_gamma(theme::highlight(), card_hover),
                    ))
                    .corner_radius(theme::RADIUS_MEDIUM)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = theme::SPACE_SM;
                            // App icon: real logo when Windows gives one,
                            // else initial in a tinted rounded square.
                            // No app-name text next to it (v17).
                            let (rect, _) = ui
                                .allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
                            if let Some(tex) = icon_tex.get(&item.app) {
                                ui.put(
                                    rect,
                                    egui::Image::new(tex)
                                        .maintain_aspect_ratio(false)
                                        .fit_to_exact_size(egui::vec2(36.0, 36.0))
                                        .corner_radius(theme::RADIUS_SMALL),
                                );
                            } else {
                                theme::surface(
                                    ui.painter(),
                                    rect,
                                    theme::RADIUS_SMALL,
                                    accent.gamma_multiply(0.18),
                                    0.0,
                                    0.0,
                                );
                                let initial = item
                                    .app
                                    .chars()
                                    .next()
                                    .unwrap_or('?')
                                    .to_uppercase()
                                    .to_string();
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    initial,
                                    egui::FontId::proportional(16.0),
                                    accent,
                                );
                            }
                            // Text column: title, then small ONE-line
                            // preview (ellipsis, never wraps).
                            let rail_w = 46.0;
                            let text_w = (ui.available_width() - rail_w - 8.0).max(80.0);
                            ui.vertical(|ui| {
                                ui.set_width(text_w);
                                ui.spacing_mut().item_spacing.y = 1.0;
                                let (title, body) = if item.title.is_empty() {
                                    (item.body.as_str(), "")
                                } else {
                                    (item.title.as_str(), item.body.as_str())
                                };
                                if !title.is_empty() {
                                    theme::one_line(
                                        ui,
                                        egui::RichText::new(crate::arabic::shape(
                                            &theme::preview_line(title),
                                        ))
                                        .size(theme::TYPE_BODY)
                                        .strong()
                                        .color(theme::text()),
                                        text_w,
                                    );
                                }
                                if !body.is_empty() {
                                    preview_paragraph(ui, body, text_w);
                                }
                            });
                            // Right rail: trash far right, aligned
                            // with the title row (same 18px height as
                            // the one-line title, so its center sits
                            // on the title's center), sent time
                            // directly under it (v17 fix). Hover
                            // turns the glyph red over a soft red disc.
                            ui.vertical(|ui| {
                                ui.set_width(rail_w);
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Min),
                                    |ui| {
                                        let (rect, resp) = ui.allocate_exact_size(
                                            egui::vec2(34.0, 22.0),
                                            egui::Sense::click(),
                                        );
                                        trash_rect = rect;
                                        let _ = theme::pointer(resp.clone());
                                        let pointer_in_trash = ui.ctx().input(|i| {
                                            i.pointer
                                                .hover_pos()
                                                .map(|p| rect.expand(3.0).contains(p))
                                                .unwrap_or(false)
                                        });
                                        let hover = ui
                                            .ctx()
                                            .animate_bool(resp.id.with("h"), pointer_in_trash);
                                        let press = ui.ctx().animate_bool(
                                            resp.id.with("p"),
                                            pointer_in_trash
                                                && ui.ctx().input(|i| i.pointer.primary_down()),
                                        );
                                        if hover > 0.01 {
                                            ui.painter().circle_filled(
                                                rect.center(),
                                                11.0 - press * 1.0,
                                                theme::danger().gamma_multiply(0.22 * hover),
                                            );
                                        }
                                        icons::draw(
                                            ui.painter(),
                                            rect.center(),
                                            icons::TRASH,
                                            14.0,
                                            theme::text_dim().lerp_to_gamma(theme::danger(), hover),
                                        );
                                        if resp.clicked() {
                                            dismiss_id = Some(item.id);
                                        }
                                    },
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Min),
                                    |ui| {
                                        theme::label(
                                            ui,
                                            egui::RichText::new(&item.time_hhmm)
                                                .size(theme::TYPE_SECTION)
                                                .color(theme::text_faint()),
                                        );
                                    },
                                );
                            });
                        });
                    });
                // Click card (not trash) opens its app.
                let card_rect = egui::Rect::from_min_max(
                    card_start,
                    egui::pos2(ui.max_rect().max.x, ui.cursor().min.y),
                );
                let card_resp = ui.interact(
                    card_rect,
                    ui.id().with(("notif-card", item.id)),
                    egui::Sense::click(),
                );
                let card_resp = theme::pointer(card_resp);
                let over_trash = ui.ctx().input(|i| {
                    i.pointer
                        .hover_pos()
                        .map(|pos| trash_rect.expand(3.0).contains(pos))
                        .unwrap_or(false)
                });
                let hover_v = ui.ctx().animate_bool(
                    ui.id().with(("notif-hover", item.id)),
                    card_resp.hovered() && !over_trash,
                );
                ui.memory_mut(|m| {
                    m.data
                        .insert_temp(ui.id().with(("notif-hover-v", item.id)), hover_v)
                });
                if card_resp.clicked() {
                    let pos = card_resp
                        .interact_pointer_pos()
                        .unwrap_or(card_rect.center());
                    // v18: ONE interact routes the click. The old
                    // code registered this card overlay AFTER the
                    // trash button, so egui gave the click to the
                    // card and the trash never fired.
                    match click_action(pos, trash_rect) {
                        ClickAction::Dismiss => dismiss_id = Some(item.id),
                        ClickAction::Open => {
                            open_item = Some((item.app_id.clone(), item.app.clone()))
                        }
                    }
                }
                ui.add_space(theme::SPACE_SM - 2.0);
            }
            if let Some((app_id, app)) = open_item {
                let _ = cmd.send(NotifCmd::Open { app_id, app });
            }
            if let Some(id) = dismiss_id {
                dismissed.insert(id);
                state.items.retain(|i| i.id != id);
                let _ = cmd.send(NotifCmd::Dismiss(id));
            }
        });
}

/// Small preview under the title: exactly ONE line with an
/// ellipsis (v17 fix — wrapping to a second line broke the
/// icon/title alignment). Fixed height matches the title row
/// rhythm, so every card lines up the same way.
fn preview_paragraph(ui: &mut egui::Ui, body: &str, width: f32) {
    let text = crate::arabic::shape(&theme::preview_line(body));
    let mut job = egui::text::LayoutJob::simple(
        text,
        egui::FontId::proportional(theme::TYPE_DIM),
        theme::text_dim(),
        width,
    );
    job.wrap.max_rows = 1;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, galley.size().y.max(15.0)),
        egui::Sense::hover(),
    );
    ui.painter().galley(rect.min, galley, theme::text_dim());
}

#[derive(Debug, PartialEq)]
enum ClickAction {
    Dismiss,
    Open,
}
fn click_action(pos: egui::Pos2, trash_rect: egui::Rect) -> ClickAction {
    if trash_rect.expand(5.0).contains(pos) {
        ClickAction::Dismiss
    } else {
        ClickAction::Open
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trash_click_dismisses_card_click_opens() {
        let trash = egui::Rect::from_min_size(egui::pos2(360.0, 10.0), egui::vec2(34.0, 22.0));
        assert_eq!(click_action(trash.center(), trash), ClickAction::Dismiss);
        assert_eq!(
            click_action(egui::pos2(100.0, 20.0), trash),
            ClickAction::Open
        );
    }
}
