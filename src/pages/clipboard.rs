use crate::config::ClipboardPins;
use crate::icons;
use crate::state::{clip_is_pinned, clip_pin_key, clip_sorted, ClipCmd, ClipKind, ClipState};
use crate::theme;
use eframe::egui;
use std::collections::HashMap;
use std::sync::mpsc::Sender;

/// Clipboard page (31 Dec 2026): every copy — text, images,
/// files — captured by win/clipboard.rs and merged with the
/// Win+V history when Windows allows reading it. Click an
/// item to put it back on the
/// Windows clipboard, trash deletes it from history, Clear
/// All clears history. The pin is Brim-only: pinned items
/// float to the top here and the pin survives restarts
/// (clipboard-pins.json); Windows' own pin is untouched.
pub struct ClipPageState {
    pub pins: ClipboardPins,
    /// Decoded image thumbnails by item id, bounded.
    tex: HashMap<String, egui::TextureHandle>,
    tex_order: std::collections::VecDeque<String>,
}

impl Default for ClipPageState {
    fn default() -> Self {
        Self {
            pins: ClipboardPins::load(),
            tex: HashMap::new(),
            tex_order: std::collections::VecDeque::new(),
        }
    }
}

impl ClipPageState {
    fn texture(
        &mut self,
        ctx: &egui::Context,
        id: &str,
        bytes: &[u8],
    ) -> Option<egui::TextureHandle> {
        if let Some(t) = self.tex.get(id) {
            return Some(t.clone());
        }
        let img = image::load_from_memory(bytes).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 || w > 4096 || h > 4096 {
            return None;
        }
        let tex = ctx.load_texture(
            format!("clip-{id}"),
            egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw()),
            egui::TextureOptions::LINEAR,
        );
        // Bound the cache (audit P-1 pattern): at most 12
        // thumbnails, oldest out first.
        self.tex_order.push_back(id.to_string());
        while self.tex_order.len() > 12 {
            if let Some(old) = self.tex_order.pop_front() {
                self.tex.remove(&old);
            }
        }
        self.tex.insert(id.to_string(), tex.clone());
        Some(tex)
    }

    fn toggle_pin(&mut self, item: &crate::state::ClipItem) {
        if clip_is_pinned(item, &self.pins.keys) {
            let by_id = format!("{}:", item.id);
            let by_hash = format!(":{:x}", item.hash);
            self.pins
                .keys
                .retain(|k| !k.starts_with(&by_id) && !(item.hash != 0 && k.ends_with(&by_hash)));
        } else {
            self.pins.keys.push(clip_pin_key(item));
            self.pins.keys.truncate(50);
        }
        self.pins.save();
    }
}

pub fn ui(
    ui: &mut egui::Ui,
    state: &ClipState,
    page: &mut ClipPageState,
    cmd: &Sender<ClipCmd>,
    accent: egui::Color32,
) {
    // Header: title + count, Clear All pill top-right.
    ui.horizontal(|ui| {
        icons::ui_icon(ui, icons::CLIPBOARD, theme::ICON_LG - 1.0, accent);
        ui.add_space(theme::SPACE_XS / 2.0);
        theme::label(ui, theme::title("Clipboard"));
        if !state.items.is_empty() {
            theme::label(ui, theme::dim(&format!("· {}", state.items.len())));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !state.items.is_empty() {
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(96.0, 28.0), egui::Sense::click());
                let resp = theme::pointer(resp);
                let (hover, press) = theme::interaction(ui, &resp);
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
                icons::draw(
                    ui.painter(),
                    egui::pos2(rect.min.x + 18.0, rect.center().y),
                    icons::TRASH,
                    11.5,
                    theme::text_faint().lerp_to_gamma(theme::danger_soft(), hover),
                );
                ui.painter().text(
                    egui::pos2(rect.min.x + 29.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "Clear All",
                    egui::FontId::proportional(theme::TYPE_LABEL),
                    theme::text_dim().lerp_to_gamma(theme::text(), hover),
                );
                if resp.clicked() {
                    let _ = cmd.send(ClipCmd::ClearAll);
                }
            }
        });
    });
    ui.add_space(theme::SPACE_SM - 2.0);

    // No status/diagnostic paragraph (31 Dec 2026 user
    // request — the capture-mode explanation looked bad).
    // Capture state stays in the log, not on the page.
    if state.items.is_empty() {
        let (title, body) = if !state.loaded {
            ("Loading…", "Reading clipboard")
        } else {
            (
                "Nothing copied yet",
                "Copy text, an image or files anywhere in Windows — it shows here and in Win+V.",
            )
        };
        theme::empty_state(ui, icons::CLIPBOARD, title, body, accent);
        return;
    }

    let items = clip_sorted(&state.items, &page.pins.keys);
    let pinned_count = items
        .iter()
        .filter(|i| clip_is_pinned(i, &page.pins.keys))
        .count();
    let mut use_id: Option<String> = None;
    let mut delete_id: Option<String> = None;
    let mut pin_item: Option<crate::state::ClipItem> = None;

    egui::ScrollArea::vertical()
        .max_height(ui.available_height())
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);
            for (idx, item) in items.iter().enumerate() {
                if idx == 0 && pinned_count > 0 {
                    theme::label(ui, theme::section("PINNED IN BRIM"));
                    ui.add_space(4.0);
                }
                if idx == pinned_count && pinned_count > 0 {
                    ui.add_space(2.0);
                    theme::label(ui, theme::section("HISTORY · SAME AS WIN+V"));
                    ui.add_space(4.0);
                }
                let pinned = clip_is_pinned(item, &page.pins.keys);
                let card_h = if item.kind == ClipKind::Image {
                    76.0
                } else {
                    52.0
                };
                let (rect, resp) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), card_h),
                    egui::Sense::click(),
                );
                let resp = theme::pointer(resp);
                let (hover, press) = theme::interaction(ui, &resp);
                theme::surface(
                    ui.painter(),
                    rect,
                    theme::RADIUS_MEDIUM,
                    theme::card().lerp_to_gamma(theme::card_hover(), hover),
                    hover,
                    press,
                );
                if pinned {
                    // Accent edge marks Brim-pinned items.
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())),
                        1.5,
                        accent,
                    );
                }
                theme::focus_ring(ui.painter(), rect, theme::RADIUS_MEDIUM, &resp, accent);

                // Kind icon / image thumbnail on the left.
                let thumb_rect = if item.kind == ClipKind::Image {
                    egui::Rect::from_min_size(
                        egui::pos2(rect.min.x + 8.0, rect.min.y + 8.0),
                        egui::vec2(92.0, card_h - 16.0),
                    )
                } else {
                    egui::Rect::from_center_size(
                        egui::pos2(rect.min.x + 30.0, rect.center().y),
                        egui::vec2(44.0, card_h - 12.0),
                    )
                };
                let mut drew_image = false;
                if item.kind == ClipKind::Image {
                    if let Some(bytes) = &item.image_png {
                        if let Some(tex) = page.texture(ui.ctx(), &item.id, bytes) {
                            // Rounded corners + cover crop
                            // (31 Dec 2026: image is just the
                            // rounded image, no label beside it).
                            let size = tex.size_vec2();
                            let rect_aspect = thumb_rect.width() / thumb_rect.height();
                            let img_aspect = size.x / size.y.max(1.0);
                            let uv = if img_aspect > rect_aspect {
                                let w = rect_aspect / img_aspect;
                                egui::Rect::from_min_max(
                                    egui::pos2((1.0 - w) / 2.0, 0.0),
                                    egui::pos2((1.0 + w) / 2.0, 1.0),
                                )
                            } else {
                                let h = img_aspect / rect_aspect;
                                egui::Rect::from_min_max(
                                    egui::pos2(0.0, (1.0 - h) / 2.0),
                                    egui::pos2(1.0, (1.0 + h) / 2.0),
                                )
                            };
                            ui.painter().add(
                                egui::epaint::RectShape::filled(
                                    thumb_rect,
                                    theme::RADIUS_SMALL,
                                    egui::Color32::WHITE,
                                )
                                .with_texture(tex.id(), uv),
                            );
                            drew_image = true;
                        }
                    }
                }
                if !drew_image {
                    let glyph = match item.kind {
                        ClipKind::Image => icons::SEARCH,
                        ClipKind::Files => icons::SAFE,
                        _ => icons::CLIPBOARD,
                    };
                    ui.painter().circle_filled(
                        thumb_rect.center(),
                        17.0,
                        accent.gamma_multiply(0.14),
                    );
                    icons::draw(ui.painter(), thumb_rect.center(), glyph, 17.0, accent);
                }

                // Preview: up to two lines, cropped. Image
                // items show NO text at all — the rounded
                // image speaks for itself (user request).
                let text_rect = egui::Rect::from_min_max(
                    egui::pos2(rect.min.x + 60.0, rect.min.y + 7.0),
                    egui::pos2(rect.max.x - 76.0, rect.max.y - 5.0),
                );
                if item.kind != ClipKind::Image {
                    let preview = item
                        .preview
                        .lines()
                        .map(|l| l.trim())
                        .filter(|l| !l.is_empty())
                        .take(2)
                        .collect::<Vec<_>>()
                        .join("\n");
                    let mut text_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(text_rect)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    text_ui.add(
                        egui::Label::new(
                            egui::RichText::new(crate::arabic::shape(&preview))
                                .size(theme::TYPE_BODY)
                                .color(theme::text()),
                        )
                        .truncate()
                        .selectable(false),
                    );
                }

                // Pin + trash on the right, pointer cursor,
                // trash warms red on hover (notification style).
                let pin_rect = egui::Rect::from_center_size(
                    egui::pos2(rect.max.x - 52.0, rect.center().y),
                    egui::vec2(28.0, 28.0),
                );
                let pin_resp = ui.interact(pin_rect, resp.id.with("pin"), egui::Sense::click());
                let pin_resp = theme::pointer(pin_resp);
                let pin_hover = ui
                    .ctx()
                    .animate_bool(resp.id.with("pinh"), pin_resp.hovered());
                if pinned || pin_hover > 0.01 {
                    ui.painter().circle_filled(
                        pin_rect.center(),
                        13.0,
                        accent.gamma_multiply(0.12 + 0.12 * pin_hover),
                    );
                }
                icons::draw(
                    ui.painter(),
                    pin_rect.center(),
                    icons::PIN,
                    16.5,
                    if pinned {
                        accent
                    } else {
                        theme::text_faint().lerp_to_gamma(accent, pin_hover)
                    },
                );
                if pin_resp.clicked() {
                    pin_item = Some(item.clone());
                }

                let trash_rect = egui::Rect::from_center_size(
                    egui::pos2(rect.max.x - 20.0, rect.center().y),
                    egui::vec2(28.0, 28.0),
                );
                let trash_resp =
                    ui.interact(trash_rect, resp.id.with("trash"), egui::Sense::click());
                let trash_resp = theme::pointer(trash_resp);
                let trash_hover = ui
                    .ctx()
                    .animate_bool(resp.id.with("trashh"), trash_resp.hovered());
                icons::draw(
                    ui.painter(),
                    trash_rect.center(),
                    icons::TRASH,
                    16.5,
                    theme::text_faint().lerp_to_gamma(theme::danger_soft(), trash_hover),
                );
                if trash_resp.clicked() {
                    delete_id = Some(item.id.clone());
                } else if resp.clicked() {
                    use_id = Some(item.id.clone());
                }
                ui.add_space(6.0);
            }
        });

    if let Some(item) = pin_item {
        page.toggle_pin(&item);
    }
    if let Some(id) = delete_id {
        let _ = cmd.send(ClipCmd::Delete(id));
    } else if let Some(id) = use_id {
        let _ = cmd.send(ClipCmd::Use(id));
    }
}
