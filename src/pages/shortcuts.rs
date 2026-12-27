use crate::config::Config;
use crate::icons;
use crate::theme;
use eframe::egui;
use std::path::Path;
use std::sync::{Arc, Mutex};

// v18: picker state uses CONSTANT ids. The old code stored the
// open flag under ui.id() inside the header's child Ui but read
// it under the page Ui's id — different ids, so Add app appeared
// to do nothing at all.
fn picker_open_id() -> egui::Id {
    egui::Id::new("tiny-apps-picker-open")
}
fn apps_slot_id() -> egui::Id {
    egui::Id::new("tiny-apps-list-slot")
}
fn search_id() -> egui::Id {
    egui::Id::new("tiny-apps-search")
}
fn icon_cache_id() -> egui::Id {
    egui::Id::new("tiny-apps-icon-cache")
}
type AppsSlot = Arc<Mutex<Option<Vec<(String, String)>>>>;
type IconCache = Arc<Mutex<std::collections::HashMap<String, Option<egui::TextureHandle>>>>;

/// v19 real app icon texture, extracted once per path and
/// cached (failures cached too, so a bad path is not retried
/// every frame). None -> caller draws the initial-letter tile.
fn icon_tex(ui: &egui::Ui, path: &str) -> Option<egui::TextureHandle> {
    let cache: IconCache = ui
        .memory(|m| m.data.get_temp(icon_cache_id()))
        .unwrap_or_else(|| {
            let c: IconCache = Arc::new(Mutex::new(Default::default()));
            ui.memory_mut(|m| m.data.insert_temp(icon_cache_id(), c.clone()));
            c
        });
    if let Ok(g) = cache.lock() {
        if let Some(v) = g.get(path) {
            return v.clone();
        }
    }
    let tex = crate::win::app_icon_rgba(path).map(|(w, h, rgba)| {
        let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        ui.ctx().load_texture(
            format!("app-icon-{path}"),
            color,
            egui::TextureOptions::LINEAR,
        )
    });
    if let Ok(mut g) = cache.lock() {
        if g.len() >= 64 {
            g.clear();
        }
        g.insert(path.to_string(), tex.clone());
    }
    tex
}

fn draw_app_icon(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    path: &str,
    name: &str,
    accent: egui::Color32,
    radius: f32,
) {
    if let Some(tex) = icon_tex(ui, path) {
        ui.put(
            rect,
            egui::Image::new(&tex)
                .maintain_aspect_ratio(true)
                .fit_to_exact_size(rect.size())
                .corner_radius(radius),
        );
    } else {
        theme::surface(
            ui.painter(),
            rect,
            radius,
            accent.gamma_multiply(0.18),
            0.0,
            0.0,
        );
        let initial = name
            .chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .to_string();
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            initial,
            egui::FontId::proportional(rect.height() * 0.45),
            accent,
        );
    }
}

/// Shortcuts page (v15): user-chosen programs. Add via the
/// Windows file picker or by dropping .exe/.lnk files onto the
/// page; click a tile to launch; small x removes it. Paths
/// persist in config. Tiles and picker rows show the real
/// program icon (v19, SHGetFileInfo + HICON->RGBA, cached);
/// initial letter only as a fallback.
pub fn ui(ui: &mut egui::Ui, cfg: &mut Config, accent: egui::Color32) -> bool {
    let mut changed = false;
    // Drag-drop .exe/.lnk onto the page to add.
    let dropped: Vec<String> = ui.ctx().input(|i| {
        i.raw
            .dropped_files
            .iter()
            .filter_map(|f| f.path.as_ref().map(|p| p.to_string_lossy().into_owned()))
            .collect()
    });
    for p in dropped {
        let lower = p.to_lowercase();
        if (lower.ends_with(".exe") || lower.ends_with(".lnk")) && !cfg.shortcuts.contains(&p) {
            cfg.shortcuts.push(p);
            changed = true;
        }
    }

    ui.horizontal(|ui| {
        icons::ui_icon(ui, icons::GRID, theme::ICON_LG - 1.0, accent);
        ui.add_space(theme::SPACE_XS / 2.0);
        theme::label(ui, theme::title("Shortcuts"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(86.0, 28.0), egui::Sense::click());
            let resp = theme::pointer(resp);
            let (hover, press) = theme::interaction(ui, &resp);
            theme::surface(
                ui.painter(),
                rect,
                theme::RADIUS_MEDIUM,
                accent.gamma_multiply(0.20 + hover * 0.16),
                hover,
                press,
            );
            theme::focus_ring(ui.painter(), rect, theme::RADIUS_MEDIUM, &resp, accent);
            icons::draw(
                ui.painter(),
                egui::pos2(rect.min.x + 17.0, rect.center().y),
                icons::PLUS,
                13.0,
                accent,
            );
            ui.painter().text(
                egui::pos2(rect.min.x + 28.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                "Add app",
                egui::FontId::proportional(theme::TYPE_LABEL),
                theme::text(),
            );
            if resp.clicked() {
                // Add opens the installed-apps list directly.
                // Enumeration runs on a thread; the panel shows
                // a loading state immediately (v18).
                let open: bool = ui
                    .memory(|m| m.data.get_temp(picker_open_id()))
                    .unwrap_or(false);
                ui.memory_mut(|m| m.data.insert_temp(picker_open_id(), !open));
                if !open {
                    let slot: AppsSlot = Arc::new(Mutex::new(None));
                    ui.memory_mut(|m| m.data.insert_temp(apps_slot_id(), slot.clone()));
                    std::thread::spawn(move || {
                        let apps = crate::win::installed_apps();
                        if let Ok(mut g) = slot.lock() {
                            *g = Some(apps);
                        }
                    });
                }
            }
        });
    });
    ui.add_space(theme::SPACE_XS);
    theme::label(
        ui,
        theme::faint("Add from installed apps, or drop .exe / .lnk here."),
    );
    ui.add_space(theme::SPACE_SM);
    // Installed-apps picker panel (v16).
    let picker_open: bool = ui
        .memory(|m| m.data.get_temp(picker_open_id()))
        .unwrap_or(false);
    if picker_open {
        let slot: Option<AppsSlot> = ui.memory(|m| m.data.get_temp(apps_slot_id()));
        let apps_opt: Option<Vec<(String, String)>> = slot
            .as_ref()
            .and_then(|s| s.lock().ok().and_then(|g| g.clone()));
        if apps_opt.is_none() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(80));
        }
        let apps: Vec<(String, String)> = apps_opt.clone().unwrap_or_default();
        let mut search: String = ui
            .memory(|m| m.data.get_temp(search_id()))
            .unwrap_or_default();
        ui.horizontal(|ui| {
            // v19 clean search field: soft pill, no harsh box.
            let (srect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width() - 92.0, 32.0),
                egui::Sense::hover(),
            );
            theme::surface(
                ui.painter(),
                srect,
                theme::RADIUS_LARGE,
                theme::card(),
                0.0,
                0.0,
            );
            icons::draw(
                ui.painter(),
                egui::pos2(srect.min.x + 16.0, srect.center().y),
                icons::SEARCH,
                14.0,
                theme::text_faint(),
            );
            let mut child =
                ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                    egui::pos2(srect.min.x + 28.0, srect.min.y + 4.0),
                    egui::vec2(srect.width() - 36.0, 24.0),
                )));
            let search_resp = child.add_sized(
                [srect.width() - 36.0, 24.0],
                egui::TextEdit::singleline(&mut search)
                    .hint_text("Search installed apps…")
                    .frame(false),
            );
            if search_resp.has_focus() {
                ui.painter().rect_stroke(
                    srect,
                    theme::RADIUS_LARGE,
                    egui::Stroke::new(theme::BORDER_W, accent.gamma_multiply(0.7)),
                    egui::StrokeKind::Inside,
                );
            }
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(84.0, 30.0), egui::Sense::click());
            let resp = theme::pointer(resp);
            let (hover, press) = theme::interaction(ui, &resp);
            theme::surface(
                ui.painter(),
                rect,
                15.0,
                theme::card_hover().gamma_multiply(0.65 + hover * 0.55),
                hover,
                press,
            );
            theme::focus_ring(ui.painter(), rect, 15.0, &resp, accent);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Browse…",
                egui::FontId::proportional(theme::TYPE_LABEL),
                theme::text(),
            );
            if resp.clicked() {
                if let Some(p) = crate::win::pick_program() {
                    if !cfg.shortcuts.contains(&p) {
                        cfg.shortcuts.push(p);
                        changed = true;
                    }
                    // Choosing an app closes the picker (v19).
                    ui.memory_mut(|m| m.data.insert_temp(picker_open_id(), false));
                }
            }
        });
        ui.memory_mut(|m| m.data.insert_temp(search_id(), search.clone()));
        ui.add_space(theme::SPACE_SM - 2.0);
        let q = search.to_lowercase();
        egui::ScrollArea::vertical()
            .max_height(ui.available_height())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 6.0);
                let mut shown = 0;
                for (name, path) in &apps {
                    if !q.is_empty() && !name.to_lowercase().contains(&q) {
                        continue;
                    }
                    shown += 1;
                    let added = cfg.shortcuts.contains(path);
                    let (rect, resp) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 40.0),
                        egui::Sense::click(),
                    );
                    let resp = if added { resp } else { theme::pointer(resp) };
                    let (hover, press) = theme::interaction(ui, &resp);
                    let hover = if added { 0.0 } else { hover };
                    theme::surface(
                        ui.painter(),
                        rect,
                        theme::RADIUS_MEDIUM - 2.0,
                        theme::card().lerp_to_gamma(theme::card_hover(), hover),
                        hover,
                        if added { 0.0 } else { press },
                    );
                    theme::focus_ring(
                        ui.painter(),
                        rect,
                        theme::RADIUS_MEDIUM - 2.0,
                        &resp,
                        accent,
                    );
                    let av = egui::Rect::from_center_size(
                        egui::pos2(rect.min.x + 26.0, rect.center().y),
                        egui::vec2(32.0, 32.0),
                    );
                    draw_app_icon(ui, av, path, name, accent, theme::RADIUS_SMALL - 1.0);
                    ui.painter().text(
                        egui::pos2(rect.min.x + 52.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        crate::arabic::shape(name),
                        egui::FontId::proportional(13.5),
                        if added {
                            theme::text_dim()
                        } else {
                            theme::text()
                        },
                    );
                    ui.painter().text(
                        egui::pos2(rect.max.x - 14.0, rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        if added { "Added ✓" } else { "+ Add" },
                        egui::FontId::proportional(theme::TYPE_DIM),
                        if added { theme::text_faint() } else { accent },
                    );
                    if resp.clicked() && !added {
                        cfg.shortcuts.push(path.clone());
                        changed = true;
                        // Choosing an app closes the picker (v19).
                        ui.memory_mut(|m| m.data.insert_temp(picker_open_id(), false));
                    }
                    ui.add_space(5.0);
                }
                if shown == 0 {
                    if apps_opt.is_none() {
                        theme::label(ui, theme::dim("Loading installed apps…"));
                    } else {
                        theme::label(ui, theme::dim("No installed apps found — use Browse…"));
                    }
                }
            });
        return changed;
    }

    if cfg.shortcuts.is_empty() {
        theme::empty_state(
            ui,
            icons::GRID,
            "No shortcuts yet",
            "Tap Add app and choose a program",
            accent,
        );
        return changed;
    }

    let mut remove: Option<usize> = None;
    egui::ScrollArea::vertical()
        .max_height(ui.available_height())
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);
            let tile_w = 92.0;
            let per_row =
                (((ui.available_width() + 10.0) / (tile_w + 10.0)).floor() as usize).max(1);
            for (row_i, chunk) in cfg.shortcuts.clone().chunks(per_row).enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for (col_i, path) in chunk.iter().enumerate() {
                        let idx = row_i * per_row + col_i;
                        let name = display_name(path);
                        let (rect, resp) =
                            ui.allocate_exact_size(egui::vec2(tile_w, 84.0), egui::Sense::click());
                        let resp = theme::pointer(resp);
                        let (hover, press) = theme::interaction(ui, &resp);
                        theme::surface(
                            ui.painter(),
                            rect,
                            theme::RADIUS_LARGE,
                            theme::card().lerp_to_gamma(theme::card_hover(), hover),
                            hover,
                            press,
                        );
                        theme::focus_ring(ui.painter(), rect, theme::RADIUS_LARGE, &resp, accent);
                        // Initial-letter avatar.
                        let av = egui::Rect::from_center_size(
                            egui::pos2(rect.center().x, rect.min.y + 30.0),
                            egui::vec2(42.0, 42.0),
                        );
                        draw_app_icon(ui, av, path, &name, accent, theme::RADIUS_MEDIUM - 2.0);
                        // Name, one cropped line.
                        let mut name_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(egui::Rect::from_min_size(
                                    egui::pos2(rect.min.x + 4.0, rect.min.y + 58.0),
                                    egui::vec2(tile_w - 8.0, 18.0),
                                ))
                                .layout(egui::Layout::top_down(egui::Align::Center)),
                        );
                        theme::one_line(
                            &mut name_ui,
                            egui::RichText::new(crate::arabic::shape(&name))
                                .size(theme::TYPE_CAPTION)
                                .color(theme::text()),
                            tile_w - 8.0,
                        );
                        // Remove x, top-right of tile.
                        let x_rect = egui::Rect::from_center_size(
                            egui::pos2(rect.max.x - 11.0, rect.min.y + 11.0),
                            egui::vec2(18.0, 18.0),
                        );
                        let x_resp = ui.interact(x_rect, resp.id.with("x"), egui::Sense::click());
                        let x_resp = theme::pointer(x_resp);
                        let (x_hover, x_press) = theme::interaction(ui, &x_resp);
                        if x_hover > 0.01 {
                            ui.painter().circle_filled(
                                x_rect.center(),
                                9.0 - x_press * 1.0,
                                theme::danger().gamma_multiply(0.32 * x_hover),
                            );
                        }
                        icons::draw(
                            ui.painter(),
                            x_rect.center(),
                            icons::CLOSE,
                            10.0,
                            theme::text_dim().lerp_to_gamma(theme::danger_soft(), x_hover),
                        );
                        if x_resp.clicked() {
                            remove = Some(idx);
                        } else if resp.clicked() {
                            crate::win::launch_program(path);
                        }
                        ui.add_space(0.0);
                    }
                });
                ui.add_space(theme::SPACE_SM + 2.0);
            }
        });
    if let Some(idx) = remove {
        if idx < cfg.shortcuts.len() {
            cfg.shortcuts.remove(idx);
            changed = true;
        }
    }
    changed
}

pub fn display_name(path: &str) -> String {
    let p = Path::new(path);
    p.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(display_name(r"C:\Program Files\Zen\zen.exe"), "zen");
        assert_eq!(display_name(r"C:\Users\x\Desktop\VS Code.lnk"), "VS Code");
    }
}
