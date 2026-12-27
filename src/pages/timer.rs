use crate::config::Config;
use crate::icons;
use crate::theme;
use eframe::egui;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TimerTab {
    Timer,
    Pomodoro,
    Stopwatch,
}

/// What just finished, for the app to peek + beep.
pub enum TimerFinished {
    Timer,
    FocusDone,
    BreakDone,
}

/// Countdown + Pomodoro + stopwatch state (v13). Lives in the
/// app so it keeps running while the notch is collapsed/retracted;
/// the collapsed pill shows the remaining time. A running timer
/// does not survive an app restart (by design); settings persist.
pub struct TimerState {
    pub tab: TimerTab,
    /// Countdown: absolute deadline while running.
    deadline: Option<Instant>,
    /// Countdown: remaining time while paused / before start.
    paused_left: Option<Duration>,
    /// Countdown: full length of the current run (for the ring/bar).
    total: Duration,
    /// Pomodoro: currently in the break phase.
    pub break_phase: bool,
    /// Which countdown is armed: plain timer or pomodoro phase.
    pomodoro_armed: bool,
    /// Paused progress of the other mode: (left, total, break).
    parked: [Option<(Duration, Duration, bool)>; 2],
    sw_started: Option<Instant>,
    sw_elapsed: Duration,
    laps: Vec<Duration>,
}

impl TimerState {
    pub fn new(cfg: &Config) -> Self {
        Self {
            tab: TimerTab::Timer,
            deadline: None,
            paused_left: None,
            total: Duration::from_secs(cfg.timer_minutes.max(1) as u64 * 60),
            break_phase: false,
            pomodoro_armed: false,
            parked: [None; 2],
            sw_started: None,
            sw_elapsed: Duration::ZERO,
            laps: Vec::new(),
        }
    }

    pub fn countdown_running(&self) -> bool {
        self.deadline.is_some()
    }
    pub fn stopwatch_running(&self) -> bool {
        self.sw_started.is_some()
    }
    pub fn any_running(&self) -> bool {
        self.countdown_running() || self.stopwatch_running()
    }

    /// Timer page disabled in Settings: stop everything so no
    /// pill text, finish peek or beep can appear (27 Dec).
    pub fn stop_all(&mut self) {
        self.deadline = None;
        self.paused_left = Some(self.total);
        self.sw_started = None;
        self.sw_elapsed = Duration::ZERO;
        self.laps.clear();
    }

    /// Remaining countdown time, if a countdown is armed/running/paused.
    pub fn remaining(&self) -> Option<Duration> {
        if let Some(d) = self.deadline {
            Some(d.saturating_duration_since(Instant::now()))
        } else {
            self.paused_left
        }
    }

    pub fn stopwatch_elapsed(&self) -> Duration {
        self.sw_elapsed
            + self
                .sw_started
                .map(|t| t.elapsed())
                .unwrap_or(Duration::ZERO)
    }

    /// Text for the collapsed pill while something runs.
    pub fn pill_text(&self) -> Option<String> {
        if self.countdown_running() {
            self.remaining().map(fmt_mmss)
        } else if self.stopwatch_running() {
            Some(fmt_mmss(self.stopwatch_elapsed()))
        } else {
            None
        }
    }

    fn arm(&mut self, total: Duration, pomodoro: bool) {
        self.total = total;
        self.paused_left = Some(total);
        self.deadline = None;
        self.pomodoro_armed = pomodoro;
    }

    /// Show one countdown mode. A running countdown is left alone.
    fn switch(&mut self, pomodoro: bool, fresh: Duration) {
        if self.deadline.is_some()
            || (self.pomodoro_armed == pomodoro && self.paused_left.is_some())
        {
            return;
        }
        if let Some(left) = self.paused_left {
            self.parked[self.pomodoro_armed as usize] = Some((left, self.total, self.break_phase));
        }
        if let Some((left, total, brk)) = self.parked[pomodoro as usize].take() {
            self.arm(total, pomodoro);
            self.paused_left = Some(left);
            self.break_phase = brk;
        } else {
            self.break_phase = false;
            self.arm(fresh, pomodoro);
        }
    }

    fn start_pause_countdown(&mut self) {
        if let Some(d) = self.deadline.take() {
            self.paused_left = Some(d.saturating_duration_since(Instant::now()));
        } else {
            let left = self.paused_left.unwrap_or(self.total);
            self.deadline = Some(Instant::now() + left);
            self.paused_left = None;
        }
    }

    fn reset_countdown(&mut self) {
        self.deadline = None;
        self.paused_left = Some(self.total);
    }

    /// Called every frame by the app. Returns a finish event once.
    /// Pomodoro auto-advances focus -> break -> focus and keeps
    /// running; a plain timer stops at zero.
    pub fn tick(&mut self, cfg: &Config) -> Option<TimerFinished> {
        let deadline = self.deadline?;
        if Instant::now() < deadline {
            return None;
        }
        self.deadline = None;
        if self.pomodoro_armed {
            let (focus, brk) = pomo_preset(cfg);
            if self.break_phase {
                self.break_phase = false;
                self.total = Duration::from_secs(focus * 60);
                self.deadline = Some(Instant::now() + self.total);
                Some(TimerFinished::BreakDone)
            } else {
                self.break_phase = true;
                self.total = Duration::from_secs(brk * 60);
                self.deadline = Some(Instant::now() + self.total);
                Some(TimerFinished::FocusDone)
            }
        } else {
            self.paused_left = Some(self.total);
            Some(TimerFinished::Timer)
        }
    }
}

fn pomo_preset(cfg: &Config) -> (u64, u64) {
    if cfg.pomodoro_preset == 1 {
        (50, 10)
    } else {
        (25, 5)
    }
}

pub fn fmt_mmss(d: Duration) -> String {
    // Ceil so a fresh 25:00 does not instantly read 24:59.
    let secs = (d.as_secs_f64().ceil() as u64).min(99 * 3600);
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
    } else {
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }
}

fn fmt_sw(d: Duration) -> String {
    let secs = d.as_secs();
    format!(
        "{:02}:{:02}.{}",
        secs / 60,
        secs % 60,
        d.subsec_millis() / 100
    )
}

/// Returns true when persisted settings changed.
pub fn ui(
    ui: &mut egui::Ui,
    cfg: &mut Config,
    timer: &mut TimerState,
    accent: egui::Color32,
) -> bool {
    let mut changed = false;
    egui::ScrollArea::vertical()
        .max_height(ui.available_height())
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);

            // --- Tabs ---
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let tabs = [
                    (TimerTab::Timer, "Timer"),
                    (TimerTab::Pomodoro, "Pomodoro"),
                    (TimerTab::Stopwatch, "Stopwatch"),
                ];
                let total_w = 3.0 * 104.0 + 2.0 * 6.0;
                ui.add_space(((ui.available_width() - total_w) / 2.0).max(0.0));
                for (tab, label) in tabs {
                    if chip(ui, label, timer.tab == tab, 104.0, accent) {
                        timer.tab = tab;
                    }
                }
            });
            ui.add_space(theme::SPACE_SM);

            match timer.tab {
                TimerTab::Timer => {
                    let fresh = Duration::from_secs(cfg.timer_minutes.max(1) as u64 * 60);
                    timer.switch(false, fresh);
                    big_time(ui, timer.remaining().unwrap_or(timer.total), accent);
                    progress(ui, timer, accent);
                    ui.add_space(theme::SPACE_SM);
                    // Preset chips.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let presets = [5u32, 10, 15, 30, 60];
                        let total_w = presets.len() as f32 * 56.0 + 4.0 * 6.0;
                        ui.add_space(((ui.available_width() - total_w) / 2.0).max(0.0));
                        for m in presets {
                            let selected = !timer.pomodoro_armed
                                && timer.total == Duration::from_secs(m as u64 * 60);
                            if chip(ui, &format!("{m}m"), selected, 56.0, accent) {
                                cfg.timer_minutes = m;
                                changed = true;
                                timer.arm(Duration::from_secs(m as u64 * 60), false);
                            }
                        }
                    });
                    ui.add_space(theme::SPACE_SM);
                    // Custom minutes stepper.
                    ui.horizontal(|ui| {
                        let total_w = 44.0 + 90.0 + 44.0 + 12.0;
                        ui.add_space(((ui.available_width() - total_w) / 2.0).max(0.0));
                        if step_button(ui, "−", accent, cfg.timer_minutes > 1)
                            && cfg.timer_minutes > 1
                        {
                            cfg.timer_minutes -= 1;
                            changed = true;
                            timer.arm(Duration::from_secs(cfg.timer_minutes as u64 * 60), false);
                        }
                        ui.add_space(theme::SPACE_SM - 2.0);
                        ui.add_sized(
                            [90.0, 32.0],
                            egui::Label::new(
                                egui::RichText::new(format!("{} min", cfg.timer_minutes))
                                    .size(theme::TYPE_BODY + 1.0)
                                    .strong()
                                    .color(theme::text()),
                            )
                            .selectable(false),
                        );
                        if step_button(ui, "+", accent, cfg.timer_minutes < 480)
                            && cfg.timer_minutes < 480
                        {
                            cfg.timer_minutes += 1;
                            changed = true;
                            timer.arm(Duration::from_secs(cfg.timer_minutes as u64 * 60), false);
                        }
                    });
                    ui.add_space(theme::SPACE_SM + 2.0);
                    countdown_controls(ui, timer, accent);
                }
                TimerTab::Pomodoro => {
                    let (focus, _brk) = pomo_preset(cfg);
                    timer.switch(true, Duration::from_secs(focus * 60));
                    ui.vertical_centered(|ui| {
                        theme::label(
                            ui,
                            egui::RichText::new(if timer.break_phase { "Break" } else { "Focus" })
                                .size(theme::TYPE_BODY)
                                .strong()
                                .color(accent),
                        );
                    });
                    big_time(ui, timer.remaining().unwrap_or(timer.total), accent);
                    progress(ui, timer, accent);
                    ui.add_space(theme::SPACE_SM);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let total_w = 2.0 * 110.0 + 6.0;
                        ui.add_space(((ui.available_width() - total_w) / 2.0).max(0.0));
                        for (idx, label) in [(0u32, "25 / 5"), (1u32, "50 / 10")] {
                            if chip(ui, label, cfg.pomodoro_preset == idx, 110.0, accent) {
                                cfg.pomodoro_preset = idx;
                                changed = true;
                                let (f, _) = pomo_preset(cfg);
                                timer.break_phase = false;
                                timer.arm(Duration::from_secs(f * 60), true);
                            }
                        }
                    });
                    ui.add_space(theme::SPACE_SM + 2.0);
                    countdown_controls(ui, timer, accent);
                }
                TimerTab::Stopwatch => {
                    ui.vertical_centered(|ui| {
                        theme::label(
                            ui,
                            egui::RichText::new(fmt_sw(timer.stopwatch_elapsed()))
                                .size(40.0)
                                .strong()
                                .color(theme::text()),
                        );
                    });
                    ui.add_space(theme::SPACE_SM + 2.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let total_w = 130.0 + 100.0 + 100.0 + 20.0;
                        ui.add_space(((ui.available_width() - total_w) / 2.0).max(0.0));
                        let running = timer.stopwatch_running();
                        if primary_button(
                            ui,
                            if running { "Pause" } else { "Start" },
                            130.0,
                            accent,
                        ) {
                            if running {
                                timer.sw_elapsed = timer.stopwatch_elapsed();
                                timer.sw_started = None;
                            } else {
                                timer.sw_started = Some(Instant::now());
                            }
                        }
                        if secondary_button(
                            ui,
                            "Lap",
                            100.0,
                            timer.sw_elapsed > Duration::ZERO || running,
                        ) && (timer.sw_elapsed > Duration::ZERO || running)
                        {
                            timer.laps.push(timer.stopwatch_elapsed());
                        }
                        if secondary_button(ui, "Reset", 100.0, true) {
                            timer.sw_started = None;
                            timer.sw_elapsed = Duration::ZERO;
                            timer.laps.clear();
                        }
                    });
                    if !timer.laps.is_empty() {
                        ui.add_space(theme::SPACE_SM + 2.0);
                        theme::card_frame().show(ui, |ui| {
                            for (i, lap) in timer.laps.iter().enumerate().rev().take(6) {
                                ui.horizontal(|ui| {
                                    theme::label(ui, theme::dim(&format!("Lap {}", i + 1)));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            theme::label(ui, theme::body(&fmt_sw(*lap)));
                                        },
                                    );
                                });
                                ui.add_space(theme::SPACE_XS / 2.0);
                            }
                        });
                    }
                }
            }

            ui.add_space(theme::SPACE_MD);
            theme::card_frame().show(ui, |ui| {
                theme::row(ui, "Sound when done", |ui| {
                    if theme::toggle(ui, &mut cfg.timer_sound, accent) {
                        changed = true;
                    }
                });
            });
            ui.add_space(theme::SPACE_SM - 2.0);
        });
    if timer.any_running() {
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }
    changed
}

fn big_time(ui: &mut egui::Ui, left: Duration, accent: egui::Color32) {
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(220.0, 54.0), egui::Sense::hover());
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            fmt_mmss(left),
            egui::FontId::new(42.0, crate::fonts::clock_family()),
            theme::text(),
        );
        let _ = accent;
    });
}

fn progress(ui: &mut egui::Ui, timer: &TimerState, accent: egui::Color32) {
    let frac = match timer.remaining() {
        Some(left) if timer.total > Duration::ZERO => {
            (left.as_secs_f64() / timer.total.as_secs_f64()).clamp(0.0, 1.0) as f32
        }
        _ => 1.0,
    };
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 80.0).clamp(120.0, 300.0);
        ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 5.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 2.5, theme::text_faint().gamma_multiply(0.35));
        let mut fill = rect;
        fill.set_width(rect.width() * frac);
        if fill.width() > 1.0 {
            ui.painter().rect_filled(fill, 2.5, accent);
        }
    });
}

fn countdown_controls(ui: &mut egui::Ui, timer: &mut TimerState, accent: egui::Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let total_w = 150.0 + 110.0 + 10.0;
        ui.add_space(((ui.available_width() - total_w) / 2.0).max(0.0));
        let running = timer.countdown_running();
        if primary_button(ui, if running { "Pause" } else { "Start" }, 150.0, accent) {
            timer.start_pause_countdown();
        }
        if secondary_button(ui, "Reset", 110.0, true) {
            timer.reset_countdown();
        }
    });
}

fn chip(ui: &mut egui::Ui, label: &str, selected: bool, w: f32, accent: egui::Color32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 30.0), egui::Sense::click());
    let resp = theme::pointer(resp);
    let (hover, press) = theme::interaction(ui, &resp);
    theme::surface(
        ui.painter(),
        rect,
        15.0,
        if selected {
            accent.gamma_multiply(0.26 + hover * 0.08)
        } else {
            theme::card().gamma_multiply(0.55 + hover * 0.85)
        },
        hover,
        press,
    );
    if selected {
        ui.painter().rect_stroke(
            rect.shrink(press * 0.5),
            15.0,
            egui::Stroke::new(theme::BORDER_W, accent.gamma_multiply(0.55)),
            egui::StrokeKind::Inside,
        );
    }
    theme::focus_ring(ui.painter(), rect, 15.0, &resp, accent);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(theme::TYPE_LABEL),
        if selected {
            accent
        } else {
            theme::text_dim().lerp_to_gamma(theme::text(), hover)
        },
    );
    resp.clicked()
}

fn step_button(ui: &mut egui::Ui, label: &str, accent: egui::Color32, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(44.0, 32.0), egui::Sense::click());
    let resp = if enabled { theme::pointer(resp) } else { resp };
    let (hover, press) = theme::interaction(ui, &resp);
    theme::surface(
        ui.painter(),
        rect,
        theme::RADIUS_LARGE,
        theme::card_hover().gamma_multiply(if enabled { 0.6 + hover * 0.6 } else { 0.35 }),
        hover,
        press,
    );
    theme::focus_ring(ui.painter(), rect, theme::RADIUS_LARGE, &resp, accent);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(17.0),
        if enabled {
            accent
        } else {
            theme::text_faint().gamma_multiply(0.6)
        },
    );
    enabled && resp.clicked()
}

fn primary_button(ui: &mut egui::Ui, label: &str, w: f32, accent: egui::Color32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 42.0), egui::Sense::click());
    let resp = theme::pointer(resp);
    let (hover, press) = theme::interaction(ui, &resp);
    theme::surface(
        ui.painter(),
        rect,
        21.0,
        accent.gamma_multiply(0.94 + hover * 0.10 - press * 0.06),
        hover,
        press,
    );
    theme::focus_ring(ui.painter(), rect, 21.0, &resp, accent);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(14.5),
        theme::on_accent(accent),
    );
    resp.clicked()
}

fn secondary_button(ui: &mut egui::Ui, label: &str, w: f32, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 42.0), egui::Sense::click());
    let resp = if enabled { theme::pointer(resp) } else { resp };
    let (hover, press) = theme::interaction(ui, &resp);
    theme::surface(
        ui.painter(),
        rect,
        21.0,
        theme::card_hover().gamma_multiply(if enabled { 0.6 + hover * 0.6 } else { 0.35 }),
        hover,
        press,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(14.0),
        if enabled {
            theme::text()
        } else {
            theme::text_faint().gamma_multiply(0.7)
        },
    );
    enabled && resp.clicked()
}

#[allow(dead_code)]
fn _icon_ref() -> icons::Icon {
    icons::TIMER
}
