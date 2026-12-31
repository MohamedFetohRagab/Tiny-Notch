use crate::icons;
use crate::state::{notes_sorted, now_unix, parse_reminder_local, Note};
use crate::theme;
use eframe::egui;

/// Quick Notes (1 Jan 2027): clean cards in the notch page;
/// Add note / clicking a card opens the editor, which
/// expands WITH the notch at the top of the screen (user
/// correction: not middle of screen) — a roomy panel over
/// the notch area with title, body and optional reminder.
/// Notes + reminders persist in notes.json (atomic save).
pub struct NotesState {
    pub notes: Vec<Note>,
    editor: Option<Editor>,
}

struct Editor {
    id: Option<u64>,
    title: String,
    body: String,
    pinned: bool,
    /// Reminder preset in minutes from save time; None = off.
    /// Custom text wins when non-empty.
    preset_mins: Option<i64>,
    /// Existing reminder kept unless user picks Off/preset/custom.
    keep_reminder: Option<i64>,
    custom: String,
    error: String,
}

impl Default for NotesState {
    fn default() -> Self {
        Self {
            notes: crate::config::NotesStore::load(),
            editor: None,
        }
    }
}

impl NotesState {
    pub fn editor_open(&self) -> bool {
        self.editor.is_some()
    }
    fn save(&self) {
        crate::config::NotesStore::save(&self.notes);
    }
    fn open_new(&mut self) {
        self.editor = Some(Editor {
            id: None,
            title: String::new(),
            body: String::new(),
            pinned: false,
            preset_mins: None,
            keep_reminder: None,
            custom: String::new(),
            error: String::new(),
        });
    }
    fn open_existing(&mut self, note: &Note) {
        self.editor = Some(Editor {
            id: Some(note.id),
            title: note.title.clone(),
            body: note.body.clone(),
            pinned: note.pinned,
            preset_mins: None,
            keep_reminder: note.reminder_unix,
            custom: String::new(),
            error: String::new(),
        });
    }
    /// Fire due reminders once: returns titles to peek/beep.
    /// Caller gates on page enabled + tool not active.
    pub fn take_due(&mut self, now: i64) -> Vec<(u64, String)> {
        let due = crate::state::notes_due(&self.notes, now);
        if due.is_empty() {
            return Vec::new();
        }
        let fired: Vec<(u64, String)> = due
            .iter()
            .map(|n| {
                (
                    n.id,
                    if n.title.trim().is_empty() {
                        "Note reminder".to_string()
                    } else {
                        n.title.clone()
                    },
                )
            })
            .collect();
        for note in self.notes.iter_mut() {
            if due.iter().any(|d| d.id == note.id) {
                note.reminder_unix = None;
            }
        }
        self.save();
        fired
    }
    pub fn snooze(&mut self, id: u64, mins: i64) {
        if let Some(note) = self.notes.iter_mut().find(|n| n.id == id) {
            note.reminder_unix = Some(now_unix() + mins * 60);
            self.save();
        }
    }
}

fn reminder_label(unix: i64) -> String {
    let left = unix - now_unix();
    if left <= 0 {
        "Reminder due".to_string()
    } else if left < 3600 {
        format!("Remind in {}m", (left / 60).max(1))
    } else if left < 86400 {
        format!("Remind in {}h", left / 3600)
    } else {
        format!("Remind in {}d", left / 86400)
    }
}

pub fn ui(ui: &mut egui::Ui, state: &mut NotesState, accent: egui::Color32) {
    ui.horizontal(|ui| {
        icons::ui_icon(ui, icons::NOTE, theme::ICON_LG - 1.0, accent);
        ui.add_space(theme::SPACE_XS / 2.0);
        theme::label(ui, theme::title("Notes"));
        if !state.notes.is_empty() {
            theme::label(ui, theme::dim(&format!("· {}", state.notes.len())));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(104.0, 28.0), egui::Sense::click());
            let resp = theme::pointer(resp);
            let (hover, press) = theme::interaction(ui, &resp);
            theme::surface(
                ui.painter(),
                rect,
                theme::RADIUS_MEDIUM,
                accent.gamma_multiply(0.85 + hover * 0.15 - press * 0.06),
                hover,
                press,
            );
            theme::focus_ring(ui.painter(), rect, theme::RADIUS_MEDIUM, &resp, accent);
            icons::draw(
                ui.painter(),
                egui::pos2(rect.min.x + 17.0, rect.center().y),
                icons::PLUS,
                13.0,
                theme::on_accent(accent),
            );
            ui.painter().text(
                egui::pos2(rect.min.x + 28.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                "Add note",
                egui::FontId::proportional(theme::TYPE_LABEL),
                theme::on_accent(accent),
            );
            if resp.clicked() {
                state.open_new();
            }
        });
    });
    ui.add_space(theme::SPACE_SM - 2.0);

    if state.notes.is_empty() {
        theme::empty_state(
            ui,
            icons::NOTE,
            "No notes yet",
            "Add a note — title, text, and a reminder if you want one.",
            accent,
        );
        return;
    }

    let notes = notes_sorted(&state.notes);
    let mut open_id: Option<u64> = None;
    let mut delete_id: Option<u64> = None;
    let mut pin_id: Option<u64> = None;
    egui::ScrollArea::vertical()
        .max_height(ui.available_height())
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);
            for note in &notes {
                let (rect, resp) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 58.0),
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
                if note.pinned {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())),
                        1.5,
                        accent,
                    );
                }
                theme::focus_ring(ui.painter(), rect, theme::RADIUS_MEDIUM, &resp, accent);
                ui.painter().circle_filled(
                    egui::pos2(rect.min.x + 28.0, rect.center().y),
                    16.0,
                    accent.gamma_multiply(0.14),
                );
                icons::draw(
                    ui.painter(),
                    egui::pos2(rect.min.x + 28.0, rect.center().y),
                    icons::NOTE,
                    16.5,
                    accent,
                );
                let title = if note.title.trim().is_empty() {
                    "Untitled".to_string()
                } else {
                    note.title.clone()
                };
                let mut sub = note
                    .body
                    .lines()
                    .map(|l| l.trim())
                    .filter(|l| !l.is_empty())
                    .take(1)
                    .collect::<Vec<_>>()
                    .join(" ");
                if let Some(t) = note.reminder_unix {
                    if !sub.is_empty() {
                        sub.push_str("  ·  ");
                    }
                    sub.push_str(&reminder_label(t));
                }
                let text_rect = egui::Rect::from_min_max(
                    egui::pos2(rect.min.x + 54.0, rect.min.y + 7.0),
                    egui::pos2(rect.max.x - 76.0, rect.max.y - 5.0),
                );
                let mut text_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(text_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                text_ui.add(
                    egui::Label::new(
                        egui::RichText::new(crate::arabic::shape(&title))
                            .size(theme::TYPE_BODY)
                            .strong()
                            .color(theme::text()),
                    )
                    .truncate()
                    .selectable(false),
                );
                if !sub.is_empty() {
                    text_ui.add(
                        egui::Label::new(
                            egui::RichText::new(crate::arabic::shape(&sub))
                                .size(theme::TYPE_DIM)
                                .color(theme::text_dim()),
                        )
                        .truncate()
                        .selectable(false),
                    );
                }
                // Pin + trash, clipboard-card style.
                let pin_rect = egui::Rect::from_center_size(
                    egui::pos2(rect.max.x - 52.0, rect.center().y),
                    egui::vec2(28.0, 28.0),
                );
                let pin_resp = theme::pointer(ui.interact(
                    pin_rect,
                    resp.id.with("pin"),
                    egui::Sense::click(),
                ));
                if note.pinned || pin_resp.hovered() {
                    ui.painter().circle_filled(
                        pin_rect.center(),
                        13.0,
                        accent.gamma_multiply(0.16),
                    );
                }
                icons::draw(
                    ui.painter(),
                    pin_rect.center(),
                    icons::PIN,
                    16.5,
                    if note.pinned {
                        accent
                    } else {
                        theme::text_faint()
                    },
                );
                let trash_rect = egui::Rect::from_center_size(
                    egui::pos2(rect.max.x - 20.0, rect.center().y),
                    egui::vec2(28.0, 28.0),
                );
                let trash_resp = theme::pointer(ui.interact(
                    trash_rect,
                    resp.id.with("trash"),
                    egui::Sense::click(),
                ));
                icons::draw(
                    ui.painter(),
                    trash_rect.center(),
                    icons::TRASH,
                    16.5,
                    theme::text_faint().lerp_to_gamma(
                        theme::danger_soft(),
                        if trash_resp.hovered() { 1.0 } else { 0.0 },
                    ),
                );
                if pin_resp.clicked() {
                    pin_id = Some(note.id);
                } else if trash_resp.clicked() {
                    delete_id = Some(note.id);
                } else if resp.clicked() {
                    open_id = Some(note.id);
                }
                ui.add_space(6.0);
            }
        });
    if let Some(id) = pin_id {
        if let Some(note) = state.notes.iter_mut().find(|n| n.id == id) {
            note.pinned = !note.pinned;
            state.save();
        }
    }
    if let Some(id) = delete_id {
        state.notes.retain(|n| n.id != id);
        state.save();
    }
    if let Some(id) = open_id {
        if let Some(note) = state.notes.iter().find(|n| n.id == id).cloned() {
            state.open_existing(&note);
        }
    }
}

/// Editor panel: expands with the notch at the top of the
/// screen (anchored top-center inside the notch window,
/// roomier than the page — title, body, reminder, actions).
/// Returns true while open so the app keeps the notch
/// expanded and the hit-rect covering the panel.
pub fn editor_ui(ctx: &egui::Context, state: &mut NotesState, accent: egui::Color32) {
    if state.editor.is_none() {
        return;
    }
    let mut close = false;
    let mut save = false;
    let mut delete = false;
    egui::Window::new("note-editor")
        .title_bar(false)
        .resizable(false)
        .movable(false)
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 6.0))
        .fixed_size(egui::vec2(540.0, 372.0))
        .frame(
            egui::Frame::new()
                .fill(theme::card())
                .stroke(egui::Stroke::new(theme::BORDER_W, theme::border()))
                .corner_radius(22.0)
                .inner_margin(egui::Margin::symmetric(18, 14))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 24,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(90),
                }),
        )
        .show(ctx, |ui| {
            let editor = state.editor.as_mut().unwrap();
            ui.horizontal(|ui| {
                icons::ui_icon(ui, icons::NOTE, 18.0, accent);
                ui.add_space(4.0);
                theme::label(
                    ui,
                    theme::title(if editor.id.is_some() {
                        "Edit note"
                    } else {
                        "New note"
                    }),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new(
                            egui::RichText::new(if editor.pinned { "Pinned" } else { "Pin" })
                                .color(if editor.pinned {
                                    accent
                                } else {
                                    theme::text_dim()
                                }),
                        ))
                        .clicked()
                    {
                        editor.pinned = !editor.pinned;
                    }
                });
            });
            ui.add_space(10.0);
            ui.add(
                egui::TextEdit::singleline(&mut editor.title)
                    .hint_text("Title")
                    .font(egui::FontId::proportional(16.0))
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);
            ui.add(
                egui::TextEdit::multiline(&mut editor.body)
                    .hint_text("Write your note…")
                    .desired_rows(6)
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                icons::ui_icon(ui, icons::BELL, 15.0, accent);
                ui.add_space(2.0);
                theme::label(ui, theme::body("Remind me"));
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for (label, mins) in [
                    ("Off", None),
                    ("15 min", Some(15)),
                    ("1 hour", Some(60)),
                    ("3 hours", Some(180)),
                    ("Tomorrow", Some(24 * 60)),
                ] {
                    let selected = editor.preset_mins == mins
                        && editor.custom.trim().is_empty()
                        && !(mins.is_none() && editor.keep_reminder.is_some());
                    if ui
                        .add(egui::Button::new(label).selected(selected))
                        .clicked()
                    {
                        editor.preset_mins = mins;
                        editor.keep_reminder = None;
                        editor.custom.clear();
                        editor.error.clear();
                    }
                }
            });
            if let Some(t) = editor.keep_reminder {
                ui.add_space(4.0);
                theme::label(ui, theme::dim(&reminder_label(t)));
            }
            ui.add_space(6.0);
            ui.add(
                egui::TextEdit::singleline(&mut editor.custom)
                    .hint_text("or date & time: 2027-01-02 09:00")
                    .desired_width(260.0),
            );
            if !editor.error.is_empty() {
                ui.add_space(4.0);
                theme::label(
                    ui,
                    egui::RichText::new(editor.error.clone())
                        .size(theme::TYPE_DIM)
                        .color(theme::danger_soft()),
                );
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if editor.id.is_some()
                    && ui
                        .add(egui::Button::new(
                            egui::RichText::new("Delete").color(theme::danger_soft()),
                        ))
                        .clicked()
                {
                    delete = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Save note")
                                    .strong()
                                    .color(theme::on_accent(accent)),
                            )
                            .fill(accent),
                        )
                        .clicked()
                    {
                        save = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
            });
        });

    if delete {
        if let Some(id) = state.editor.as_ref().and_then(|e| e.id) {
            state.notes.retain(|n| n.id != id);
            state.save();
        }
        state.editor = None;
        return;
    }
    if close {
        state.editor = None;
        return;
    }
    if save {
        let editor = state.editor.as_mut().unwrap();
        let reminder = if !editor.custom.trim().is_empty() {
            match parse_reminder_local(&editor.custom, crate::win::local_utc_offset_secs()) {
                Some(t) if t > now_unix() => Some(t),
                _ => {
                    editor.error = "Use a future date like 2027-01-02 09:00".to_string();
                    return;
                }
            }
        } else {
            editor
                .preset_mins
                .map(|m| now_unix() + m * 60)
                .or(editor.keep_reminder)
        };
        if editor.title.trim().is_empty() && editor.body.trim().is_empty() {
            editor.error = "Write a title or some text first".to_string();
            return;
        }
        let now = now_unix();
        match editor.id {
            Some(id) => {
                if let Some(note) = state.notes.iter_mut().find(|n| n.id == id) {
                    note.title = editor.title.trim().to_string();
                    note.body = editor.body.clone();
                    note.pinned = editor.pinned;
                    // Only replace reminder when user picked one
                    // in this edit; Off clears it.
                    note.reminder_unix = reminder;
                    note.updated_unix = now;
                }
            }
            None => {
                let id = state.notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
                state.notes.insert(
                    0,
                    Note {
                        id,
                        title: editor.title.trim().to_string(),
                        body: editor.body.clone(),
                        pinned: editor.pinned,
                        reminder_unix: reminder,
                        updated_unix: now,
                    },
                );
                state.notes.truncate(200);
            }
        }
        state.save();
        state.editor = None;
    }
}
