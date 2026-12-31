use crate::icons;
use crate::theme;
use eframe::egui;
use std::path::PathBuf;

/// Shelf page (v15, like Notchi's shelf): drop files in, they
/// are COPIED to a small temp folder (session-only, cleaned on
/// clear/remove; max 10 MB per file so it stays light), then
/// drag a tile OUT to Explorer/another app to drop the copy
/// there (OLE CF_HDROP drag on Windows). Persistence was not
/// specified by the user, so it is temporary by design.
pub const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Clone)]
pub struct ShelfItem {
    pub name: String,
    pub size: u64,
    pub hash: u64,
    pub stored: PathBuf,
}

pub struct ShelfState {
    pub items: Vec<ShelfItem>,
    pub note: String,
}

impl Default for ShelfState {
    fn default() -> Self {
        let items = std::fs::read_dir(Self::shelf_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let meta = e.metadata().ok().filter(|m| m.is_file())?;
                let stored = e.path();
                Some(ShelfItem {
                    name: e.file_name().to_string_lossy().into_owned(),
                    size: meta.len(),
                    hash: content_hash(&stored),
                    stored,
                })
            })
            .collect();
        Self {
            items,
            note: String::new(),
        }
    }
}

impl ShelfState {
    fn shelf_dir() -> PathBuf {
        crate::config::config_dir().join("shelf")
    }
    fn add(&mut self, src: &PathBuf) {
        let meta = match std::fs::metadata(src) {
            Ok(m) if m.is_file() => m,
            _ => return,
        };
        if meta.len() > MAX_FILE_BYTES {
            self.note = format!(
                "{} is over 10 MB — shelf keeps small files only",
                src.file_name()
                    .map(|n| n.to_string_lossy())
                    .unwrap_or_default()
            );
            return;
        }
        // v16 dedupe: same file (name+size+content hash) never
        // enters twice.
        let hash = content_hash(src);
        let src_name = src
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if self
            .items
            .iter()
            .any(|i| i.name == src_name && i.size == meta.len() && i.hash == hash)
        {
            self.note = format!("{src_name} is already in the shelf");
            return;
        }
        let dir = Self::shelf_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            self.note = "Could not create the shelf folder".into();
            return;
        }
        let name = src
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".into());
        // Avoid collisions inside the shelf.
        let mut stored = dir.join(&name);
        let mut n = 1;
        while stored.exists() {
            stored = dir.join(format!("{n}-{name}"));
            n += 1;
        }
        match std::fs::copy(src, &stored) {
            Ok(_) => {
                self.note.clear();
                self.items.push(ShelfItem {
                    name,
                    size: meta.len(),
                    hash,
                    stored,
                });
            }
            Err(_) => self.note = format!("Could not copy {name}"),
        }
    }
    fn remove(&mut self, idx: usize) {
        if idx < self.items.len() {
            let item = self.items.remove(idx);
            if let Err(e) = std::fs::remove_file(&item.stored) {
                crate::log::warn(&format!("shelf copy delete failed: {e}"));
            }
        }
    }
    fn clear(&mut self) {
        for item in self.items.drain(..) {
            if let Err(e) = std::fs::remove_file(&item.stored) {
                crate::log::warn(&format!("shelf copy delete failed: {e}"));
            }
        }
    }
}

/// FNV-1a content hash for shelf dedupe (name+size+hash).
pub fn content_hash(path: &PathBuf) -> u64 {
    let Ok(bytes) = std::fs::read(path) else {
        return 0;
    };
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn fmt_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn ui(ui: &mut egui::Ui, shelf: &mut ShelfState, accent: egui::Color32) {
    // Files dropped anywhere on the expanded notch while the
    // Shelf page is open land here.
    let dropped: Vec<PathBuf> = ui.ctx().input(|i| {
        i.raw
            .dropped_files
            .iter()
            .filter_map(|f| f.path.clone())
            .collect()
    });
    for p in &dropped {
        shelf.add(p);
    }
    let hovering_files = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());

    ui.horizontal(|ui| {
        icons::ui_icon(ui, icons::SAFE, theme::ICON_LG, accent);
        ui.add_space(theme::SPACE_XS / 2.0);
        theme::label(ui, theme::title("Shelf"));
        if !shelf.items.is_empty() {
            theme::label(ui, theme::dim(&format!("· {}", shelf.items.len())));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !shelf.items.is_empty() {
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(70.0, 28.0), egui::Sense::click());
                let resp = theme::pointer(resp);
                let (hover, press) = theme::interaction(ui, &resp);
                theme::surface(
                    ui.painter(),
                    rect,
                    theme::RADIUS_MEDIUM,
                    theme::card_hover().gamma_multiply(0.55 + hover * 0.55),
                    hover,
                    press,
                );
                theme::focus_ring(ui.painter(), rect, theme::RADIUS_MEDIUM, &resp, accent);
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Clear",
                    egui::FontId::proportional(theme::TYPE_LABEL),
                    theme::text(),
                );
                if resp.clicked() {
                    shelf.clear();
                }
            }
        });
    });
    ui.add_space(theme::SPACE_XS);
    if !shelf.note.is_empty() {
        ui.add_space(2.0);
        theme::label(
            ui,
            egui::RichText::new(crate::arabic::shape(&shelf.note))
                .size(theme::TYPE_CAPTION)
                .color(theme::warning()),
        );
    }
    ui.add_space(theme::SPACE_SM);

    if shelf.items.is_empty() {
        // v18: soft surface, NO bordered/dashed box. Big vault
        // icon in an accent disc, one quiet line under it.
        // 31 Dec 2026: the drop box fills the whole remaining
        // page area instead of a fixed 118px-tall box.
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), ui.available_height().max(118.0)),
            egui::Sense::hover(),
        );
        let fill = if hovering_files {
            accent.gamma_multiply(0.15)
        } else {
            theme::card()
        };
        theme::surface(
            ui.painter(),
            rect,
            20.0,
            fill,
            if hovering_files { 1.0 } else { 0.0 },
            0.0,
        );
        if hovering_files {
            ui.painter().rect_stroke(
                rect,
                20.0,
                egui::Stroke::new(theme::BORDER_W, accent.gamma_multiply(0.6)),
                egui::StrokeKind::Inside,
            );
        }
        let disc = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.center().y - 18.0),
            egui::vec2(56.0, 56.0),
        );
        ui.painter()
            .circle_filled(disc.center(), 28.0, accent.gamma_multiply(0.16));
        ui.painter().circle_stroke(
            disc.center(),
            27.5,
            egui::Stroke::new(theme::BORDER_W_THIN, accent.gamma_multiply(0.35)),
        );
        icons::draw(ui.painter(), disc.center(), icons::SAFE, 34.0, accent);
        ui.painter().text(
            egui::pos2(rect.center().x, rect.center().y + 30.0),
            egui::Align2::CENTER_CENTER,
            if hovering_files {
                "Release to add"
            } else {
                "Drop files here"
            },
            egui::FontId::proportional(theme::TYPE_BODY),
            theme::text_dim(),
        );
        return;
    }

    // v15 revision: items side by side in a grid (rows wrap),
    // not a stacked list. Each tile: file icon, name, size,
    // X at the tile corner removes it from the shelf. Drag a
    // tile out to copy it anywhere (OLE CF_HDROP).
    // 31 Dec 2026: same full-area drop surface behind the grid,
    // so the shelf box fills its whole page area with items too.
    let area = ui.available_rect_before_wrap();
    theme::surface(
        ui.painter(),
        area,
        20.0,
        if hovering_files {
            accent.gamma_multiply(0.15)
        } else {
            theme::card()
        },
        if hovering_files { 1.0 } else { 0.0 },
        0.0,
    );
    if hovering_files {
        ui.painter().rect_stroke(
            area,
            20.0,
            egui::Stroke::new(theme::BORDER_W, accent.gamma_multiply(0.6)),
            egui::StrokeKind::Inside,
        );
    }
    let mut remove: Option<usize> = None;
    egui::ScrollArea::vertical()
        .max_height(ui.available_height())
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - 16.0);
                    let tile_w = 92.0;
                    let tile_h = 96.0;
                    let gap = 10.0;
                    let per_row =
                        (((ui.available_width() + gap) / (tile_w + gap)).floor() as usize).max(1);
                    for (row_i, chunk) in shelf.items.clone().chunks(per_row).enumerate() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for (col_i, item) in chunk.iter().enumerate() {
                                let idx = row_i * per_row + col_i;
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(tile_w, tile_h),
                                    egui::Sense::drag(),
                                );
                                let resp = theme::pointer(resp);
                                let (hover, press) = theme::interaction(ui, &resp);
                                let drag = if resp.dragged() { 1.0 } else { 0.0 };
                                theme::surface(
                                    ui.painter(),
                                    rect,
                                    theme::RADIUS_LARGE,
                                    // Tiles sit on the full-area card surface
                                    // now, so they use the lighter hover tone.
                                    theme::card_hover().lerp_to_gamma(
                                        accent.gamma_multiply(0.22),
                                        (hover + drag).min(1.0),
                                    ),
                                    hover,
                                    press,
                                );
                                if resp.drag_started() {
                                    crate::win::start_file_drag(&item.stored);
                                }
                                // File icon in a tinted rounded square.
                                let av = egui::Rect::from_center_size(
                                    egui::pos2(rect.center().x, rect.min.y + 30.0),
                                    egui::vec2(44.0, 44.0),
                                );
                                theme::surface(
                                    ui.painter(),
                                    av,
                                    13.0,
                                    accent.gamma_multiply(0.16),
                                    0.0,
                                    0.0,
                                );
                                let ext = item
                                    .name
                                    .rsplit('.')
                                    .next()
                                    .unwrap_or("")
                                    .chars()
                                    .take(4)
                                    .collect::<String>()
                                    .to_uppercase();
                                let ext = if ext.is_empty() || ext == item.name.to_uppercase() {
                                    "FILE".to_string()
                                } else {
                                    ext
                                };
                                ui.painter().text(
                                    av.center(),
                                    egui::Align2::CENTER_CENTER,
                                    ext,
                                    egui::FontId::proportional(theme::TYPE_DIM),
                                    accent,
                                );
                                // Name (one cropped line) + size under it.
                                let mut name_ui = ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(egui::Rect::from_min_size(
                                            egui::pos2(rect.min.x + 5.0, rect.min.y + 58.0),
                                            egui::vec2(tile_w - 10.0, 18.0),
                                        ))
                                        .layout(egui::Layout::top_down(egui::Align::Center)),
                                );
                                theme::one_line(
                                    &mut name_ui,
                                    egui::RichText::new(crate::arabic::shape(&item.name))
                                        .size(theme::TYPE_CAPTION)
                                        .strong()
                                        .color(theme::text()),
                                    tile_w - 10.0,
                                );
                                ui.painter().text(
                                    egui::pos2(rect.center().x, rect.min.y + 82.0),
                                    egui::Align2::CENTER_CENTER,
                                    fmt_size(item.size),
                                    egui::FontId::proportional(theme::TYPE_SECTION),
                                    theme::text_faint(),
                                );
                                // X on the tile corner: remove from shelf.
                                // v15 final polish: always-visible clean
                                // circular button (dark disc + light rim +
                                // crisp white X), grows and fills red on
                                // hover, pointer cursor — unmistakable.
                                let x_rect = egui::Rect::from_center_size(
                                    egui::pos2(rect.max.x - 13.0, rect.min.y + 13.0),
                                    egui::vec2(22.0, 22.0),
                                );
                                let x_resp =
                                    ui.interact(x_rect, resp.id.with("x"), egui::Sense::click());
                                let x_resp = theme::pointer(x_resp);
                                let x_hover =
                                    ui.ctx().animate_bool(resp.id.with("xh"), x_resp.hovered());
                                let x_press = ui.ctx().animate_bool(
                                    resp.id.with("xp"),
                                    x_resp.is_pointer_button_down_on(),
                                );
                                let radius = 9.0 + x_hover * 2.0 - x_press * 1.0;
                                let disc = egui::Color32::from_rgba_unmultiplied(
                                    (38.0 + x_hover * (255.0 - 38.0)) as u8,
                                    (38.0 + x_hover * (69.0 - 38.0)) as u8,
                                    (42.0 + x_hover * (58.0 - 42.0)) as u8,
                                    235,
                                );
                                ui.painter().circle_filled(x_rect.center(), radius, disc);
                                ui.painter().circle_stroke(
                                    x_rect.center(),
                                    radius,
                                    egui::Stroke::new(
                                        1.0_f32,
                                        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 70),
                                    ),
                                );
                                icons::draw(
                                    ui.painter(),
                                    x_rect.center(),
                                    icons::CLOSE,
                                    10.5,
                                    egui::Color32::WHITE,
                                );
                                if x_resp.clicked() {
                                    remove = Some(idx);
                                }
                            }
                        });
                        ui.add_space(theme::SPACE_SM + 2.0);
                    }
                });
            });
        });
    if let Some(idx) = remove {
        shelf.remove(idx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes() {
        assert_eq!(fmt_size(512), "512 B");
        assert_eq!(fmt_size(2048), "2 KB");
        assert_eq!(fmt_size(3 * 1024 * 1024), "3.0 MB");
        assert_eq!(MAX_FILE_BYTES, 10 * 1024 * 1024);
    }
}
