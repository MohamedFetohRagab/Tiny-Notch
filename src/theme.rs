//! Single design system for every page: sizes, colors, spacing, radii.
//! Notch proportions modeled on the Dynamic-Island style: a small
//! collapsed pill flush to the top edge that springs open.
//! Geometry/palette adopted from Notchi (MIT, NiAlCa — see
//! README attribution): 150x30 r14 closed, 310x60 r19 peek,
//! 220x36 r16 HUD, 420-wide page r32, black island, white
//! 0.96/0.62/0.50 text, 0.07 border, 0.08/0.15 surfaces.

use eframe::egui;

pub const COLLAPSED_W: f32 = 150.0;
pub const COLLAPSED_H: f32 = 30.0;
pub const PEEK_W: f32 = 340.0;
pub const PEEK_H: f32 = 68.0;
/// HUD peeks (volume/brightness/caps/language/mic). v10: was
/// 220x36, but inner padding (16,12) left only 188x12 of
/// content height, clipping text/icons vertically.
pub const HUD_W: f32 = 260.0;
pub const HUD_H: f32 = 48.0;
pub const EXPANDED_W: f32 = 440.0;
pub const EXPANDED_H: f32 = 268.0;

/// v9 animation architecture: ONE fixed-size transparent window,
/// sized for the largest expanded notch (Settings sliders max
/// 560x400) plus shoulder/bottom margin. The pill is animated
/// purely in the painter inside it — the OS window is never
/// resized per frame (that was the collapse jank: Windows
/// compositor + DPI rounding on every viewport resize).
/// Clicks outside the pill pass through via WS_EX_TRANSPARENT
/// toggling + a pill-shaped window region (v10; v9's
/// HTTRANSPARENT subclass never forwarded clicks to other apps).
pub const WIN_W: f32 = 608.0;
pub const WIN_H: f32 = 408.0;

pub const RADIUS_COLLAPSED: f32 = 14.0;
pub const RADIUS_EXPANDED: f32 = 32.0;
pub const RADIUS_CARD: f32 = 18.0;

// ---- Design tokens (Stage 1 UI polish) ----
// One spacing/radius/border/type scale for every page, so
// components stop inventing their own numbers. Values match
// the proportions the user already approved; this is
// consistency, not a redesign.
pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_MD: f32 = 12.0;
pub const SPACE_LG: f32 = 16.0;
pub const RADIUS_SMALL: f32 = 10.0;
pub const RADIUS_MEDIUM: f32 = 14.0;
pub const RADIUS_LARGE: f32 = 16.0;
pub const BORDER_W: f32 = 1.0;
pub const BORDER_W_THIN: f32 = 0.5;
pub const TYPE_TITLE: f32 = 15.5;
pub const TYPE_BODY: f32 = 13.0;
pub const TYPE_DIM: f32 = 12.0;
pub const TYPE_FAINT: f32 = 11.0;
pub const TYPE_SECTION: f32 = 10.5;
pub const TYPE_CAPTION: f32 = 11.5;
pub const TYPE_LABEL: f32 = 12.5;
pub const ICON_SM: f32 = 14.0;
pub const ICON_MD: f32 = 17.0;
pub const ICON_LG: f32 = 19.0;
pub const CONTROL_H: f32 = 30.0;
/// Shared semantic colors (were hard-coded per page).
pub fn danger() -> egui::Color32 {
    egui::Color32::from_rgb(255, 69, 58)
}
pub fn danger_soft() -> egui::Color32 {
    egui::Color32::from_rgb(255, 99, 88)
}
pub fn warning() -> egui::Color32 {
    egui::Color32::from_rgb(255, 159, 10)
}
/// Top-edge highlight for glass/acrylic depth: a brighter
/// rim than the border, used sparingly (pill outline, cards).
pub fn highlight() -> egui::Color32 {
    let b = palette().border;
    egui::Color32::from_rgba_unmultiplied(b.0, b.1, b.2, ((b.3 as u16 * 9) / 5).min(132) as u8)
}

pub const PAD: f32 = 18.0;
pub const NAV_H: f32 = 44.0;

// ---- v15 whole-notch styles ----
// One palette drives bg/card/border/text everywhere, so the
// Settings style selector re-skins the entire notch at once.
// Glass is semi-transparent dark + bright rim/highlight.
// Acrylic (v15 revision, user: "كان شكله جامد اوي") enables the
// real Windows acrylic backdrop (DWM system backdrop /
// SetWindowCompositionAttribute, see win::set_acrylic) and uses
// a more translucent tint so the blurred desktop shows through;
// other styles turn the backdrop off.
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: (u8, u8, u8, u8),
    pub card: (u8, u8, u8, u8),
    pub card_hover: (u8, u8, u8, u8),
    pub border: (u8, u8, u8, u8),
    pub text: (u8, u8, u8, u8),
    pub dim: (u8, u8, u8, u8),
    pub faint: (u8, u8, u8, u8),
    pub accent: (u8, u8, u8),
}
pub const STYLES: &[(&str, &str, Palette)] = &[
    // v16: every style is (near-)opaque and self-coherent.
    // Research conclusion: DWM system backdrop (Acrylic/Mica)
    // needs a non-layered window, dark-mode attribute set first,
    // and transparent clear; our fixed WS_EX_LAYERED click-through
    // window + pill region makes DWM paint the backdrop over the
    // WHOLE 608x408 window (user screenshot: gray wash + diagonal
    // mesh lines). So Acrylic/Glass are redesigned as solid
    // frosted variants that actually look good in egui.
    (
        "classic",
        "Classic Black",
        Palette {
            bg: (10, 10, 12, 255),
            card: (255, 255, 255, 20),
            card_hover: (255, 255, 255, 36),
            border: (255, 255, 255, 23),
            text: (255, 255, 255, 248),
            dim: (255, 255, 255, 170),
            faint: (255, 255, 255, 132),
            accent: (56, 189, 248),
        },
    ),
    (
        "acrylic",
        "Acrylic",
        Palette {
            bg: (27, 34, 45, 246),
            card: (255, 255, 255, 27),
            card_hover: (255, 255, 255, 45),
            border: (210, 228, 248, 54),
            text: (255, 255, 255, 252),
            dim: (226, 238, 255, 215),
            faint: (205, 222, 245, 175),
            accent: (125, 211, 252),
        },
    ),
    // v21 Glass, after the wyspa/Ripple Island screenshot the
    // user sent: warm translucent tinted glass, bright rim,
    // soft white cards. Their glass is rustyfiles' HyperGlass
    // blur engine; ours cannot blur (layered click-through
    // window), so this is a near-opaque warm tint plus an
    // album-art-colour gradient painted in the pill (app.rs)
    // and on the music page — the tint follows the song.
    (
        "glass",
        "Glass",
        Palette {
            bg: (40, 27, 30, 242),
            card: (255, 246, 240, 25),
            card_hover: (255, 246, 240, 43),
            border: (255, 232, 222, 56),
            text: (255, 255, 255, 252),
            dim: (255, 240, 235, 205),
            faint: (255, 232, 224, 165),
            accent: (251, 191, 36),
        },
    ),
    (
        "midnight",
        "Midnight Blue",
        Palette {
            bg: (8, 18, 40, 255),
            card: (96, 165, 250, 30),
            card_hover: (96, 165, 250, 50),
            border: (147, 197, 253, 48),
            text: (239, 246, 255, 252),
            dim: (191, 219, 254, 205),
            faint: (160, 200, 250, 165),
            accent: (96, 165, 250),
        },
    ),
    (
        "light",
        "Light",
        Palette {
            bg: (243, 245, 248, 255),
            card: (15, 23, 42, 16),
            card_hover: (15, 23, 42, 29),
            border: (15, 23, 42, 36),
            text: (15, 23, 42, 250),
            dim: (51, 65, 85, 220),
            faint: (90, 105, 128, 205),
            accent: (2, 132, 199),
        },
    ),
    (
        "sunset",
        "Sunset",
        Palette {
            bg: (34, 16, 26, 255),
            card: (251, 146, 60, 29),
            card_hover: (251, 146, 60, 48),
            border: (253, 186, 116, 49),
            text: (255, 247, 237, 252),
            dim: (254, 215, 170, 210),
            faint: (240, 195, 150, 175),
            accent: (251, 146, 60),
        },
    ),
];
static CURRENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub fn set_style(name: &str) {
    let i = STYLES.iter().position(|(n, _, _)| *n == name).unwrap_or(0);
    CURRENT.store(i, std::sync::atomic::Ordering::Relaxed);
}
pub fn palette() -> Palette {
    STYLES[CURRENT
        .load(std::sync::atomic::Ordering::Relaxed)
        .min(STYLES.len() - 1)]
    .2
}
pub fn current_style() -> &'static str {
    STYLES[CURRENT
        .load(std::sync::atomic::Ordering::Relaxed)
        .min(STYLES.len() - 1)]
    .0
}
pub fn is_acrylic() -> bool {
    current_style() == "acrylic"
}
pub fn is_glass() -> bool {
    current_style() == "glass"
}
pub fn style_accent() -> egui::Color32 {
    let a = palette().accent;
    egui::Color32::from_rgb(a.0, a.1, a.2)
}
fn c(t: (u8, u8, u8, u8)) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(t.0, t.1, t.2, t.3)
}
pub fn bg() -> egui::Color32 {
    c(palette().bg)
}
pub fn card() -> egui::Color32 {
    c(palette().card)
}
pub fn card_hover() -> egui::Color32 {
    c(palette().card_hover)
}
pub fn border() -> egui::Color32 {
    c(palette().border)
}
pub fn text() -> egui::Color32 {
    c(palette().text)
}
pub fn text_dim() -> egui::Color32 {
    c(palette().dim)
}
pub fn text_faint() -> egui::Color32 {
    c(palette().faint)
}

/// Foreground that stays readable on a filled accent surface
/// (white/amber accents need dark text, saturated ones white).
pub fn on_accent(accent: egui::Color32) -> egui::Color32 {
    let lum = 0.2126 * accent.r() as f32 + 0.7152 * accent.g() as f32 + 0.0722 * accent.b() as f32;
    if lum > 150.0 {
        egui::Color32::from_rgb(18, 22, 28)
    } else {
        egui::Color32::WHITE
    }
}

/// Animated (hover, press) amounts in 0..=1 for a response.
/// One place, so every control eases at the same rate.
pub fn interaction(ui: &egui::Ui, resp: &egui::Response) -> (f32, f32) {
    (
        ui.ctx().animate_bool(resp.id.with("h"), resp.hovered()),
        ui.ctx()
            .animate_bool(resp.id.with("p"), resp.is_pointer_button_down_on()),
    )
}

/// The shared surface recipe: fill, hairline rim that brightens
/// on hover, and a restrained top-edge highlight (the glass
/// cue; no gradient wash, no fake blur). `press` insets the
/// surface by half a point so controls feel pressed, not moved.
pub fn surface(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: f32,
    fill: egui::Color32,
    hover: f32,
    press: f32,
) {
    let rect = rect.shrink(press * 0.5);
    painter.rect_filled(rect, radius, fill);
    let rim = border().lerp_to_gamma(highlight(), hover.clamp(0.0, 1.0));
    painter.rect_stroke(
        rect,
        radius,
        egui::Stroke::new(BORDER_W_THIN, rim),
        egui::StrokeKind::Inside,
    );
    if rect.width() > radius * 2.0 + SPACE_SM {
        let hi = egui::Rect::from_min_size(
            egui::pos2(rect.min.x + radius, rect.min.y + 1.0),
            egui::vec2(rect.width() - radius * 2.0, 1.0),
        );
        painter.rect_filled(hi, 0.5, highlight().gamma_multiply(0.45));
    }
}

/// Keyboard-focus ring, drawn only when the control has focus.
pub fn focus_ring(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: f32,
    resp: &egui::Response,
    accent: egui::Color32,
) {
    if resp.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            radius + 2.0,
            egui::Stroke::new(1.5_f32, accent.gamma_multiply(0.85)),
            egui::StrokeKind::Outside,
        );
    }
}

/// Themed slider (accent rail/handle, no value box) so Settings
/// and Water sliders match instead of using egui defaults.
/// Style changes are scoped and restored.
pub fn slider<T: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
    accent: egui::Color32,
) -> egui::Response {
    let old = (**ui.style()).clone();
    {
        let v = &mut ui.style_mut().visuals;
        v.selection.bg_fill = accent.gamma_multiply(0.75);
        v.widgets.inactive.weak_bg_fill = card_hover();
        v.widgets.hovered.weak_bg_fill = card_hover();
        v.widgets.active.weak_bg_fill = card_hover();
        v.widgets.inactive.bg_fill = accent.gamma_multiply(0.85);
        v.widgets.hovered.bg_fill = accent;
        v.widgets.active.bg_fill = accent;
        v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, on_accent(accent));
        v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, on_accent(accent));
        v.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, on_accent(accent));
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
        ] {
            w.corner_radius = egui::CornerRadius::same(8);
            w.expansion = 0.0;
        }
    }
    let resp = pointer(ui.add_sized(
        [150.0, 20.0],
        egui::Slider::new(value, range).show_value(false),
    ));
    *ui.style_mut() = old;
    resp
}

pub fn title(s: &str) -> egui::RichText {
    egui::RichText::new(crate::arabic::shape(s))
        .size(TYPE_TITLE)
        .strong()
        .color(text())
}
pub fn body(s: &str) -> egui::RichText {
    egui::RichText::new(crate::arabic::shape(s))
        .size(TYPE_BODY)
        .color(text())
}
pub fn dim(s: &str) -> egui::RichText {
    egui::RichText::new(crate::arabic::shape(s))
        .size(TYPE_DIM)
        .color(text_dim())
}
pub fn faint(s: &str) -> egui::RichText {
    egui::RichText::new(crate::arabic::shape(s))
        .size(TYPE_FAINT)
        .color(text_faint())
}
pub fn section(s: &str) -> egui::RichText {
    egui::RichText::new(crate::arabic::shape(s).to_uppercase())
        .size(TYPE_SECTION)
        .strong()
        .color(text_dim())
}

/// Non-selectable label (user-select: none, v11). EVERY text
/// element goes through here or Label::selectable(false) —
/// never ui.label, whose selectability depends on style state.
pub fn label(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>) -> egui::Response {
    ui.add(egui::Label::new(text).selectable(false))
}

/// Card frame used by list rows and settings groups.
pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(card())
        .stroke(egui::Stroke::new(BORDER_W, border()))
        .corner_radius(RADIUS_CARD)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .shadow(egui::Shadow {
            offset: [0, 3],
            blur: 12,
            spread: 0,
            color: egui::Color32::from_black_alpha(if current_style() == "light" {
                16
            } else {
                30
            }),
        })
}

/// Empty-state block: big native icon in a tinted circle, title, hint.
pub fn empty_state(
    ui: &mut egui::Ui,
    glyph: crate::icons::Icon,
    head: &str,
    hint: &str,
    accent: egui::Color32,
) {
    ui.vertical_centered(|ui| {
        ui.add_space(SPACE_LG + 2.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(56.0, 56.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(rect.center(), 28.0, accent.gamma_multiply(0.14));
        ui.painter().circle_stroke(
            rect.center(),
            27.5,
            egui::Stroke::new(BORDER_W_THIN, accent.gamma_multiply(0.35)),
        );
        crate::icons::draw(ui.painter(), rect.center(), glyph, 26.0, accent);
        ui.add_space(SPACE_SM);
        label(ui, title(head));
        ui.add_space(SPACE_XS / 2.0);
        label(ui, dim(hint));
    });
}

/// Every clickable element shows the hand/pointer cursor on hover.
/// Wrap every interactable response with this.
pub fn pointer(resp: egui::Response) -> egui::Response {
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// iOS-style toggle switch. Returns true when flipped.
pub fn toggle(ui: &mut egui::Ui, on: &mut bool, accent: egui::Color32) -> bool {
    let size = egui::vec2(40.0, 23.0);
    let enabled = ui.is_enabled();
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let resp = if enabled { pointer(resp) } else { resp };
    let (hover, press) = interaction(ui, &resp);
    let t = ui.ctx().animate_bool(resp.id, *on);
    // Off track follows the palette (readable on Light too);
    // on track is the accent. Disabled fades the whole switch.
    let off = card_hover().gamma_multiply(1.6);
    let mut track = egui::Color32::from_rgba_unmultiplied(
        lerp_u8(off.r(), accent.r(), t),
        lerp_u8(off.g(), accent.g(), t),
        lerp_u8(off.b(), accent.b(), t),
        255,
    );
    if !enabled {
        track = track.gamma_multiply(0.45);
    }
    ui.painter().rect_filled(rect, 11.5, track);
    if hover > 0.01 && enabled {
        ui.painter().rect_filled(
            rect,
            11.5,
            egui::Color32::from_white_alpha((16.0 * hover) as u8),
        );
    }
    ui.painter().rect_stroke(
        rect,
        11.5,
        egui::Stroke::new(BORDER_W_THIN, border()),
        egui::StrokeKind::Inside,
    );
    let knob_x = egui::lerp((rect.min.x + 11.5)..=(rect.max.x - 11.5), t);
    let knob_r = 9.0 - press * 0.7;
    ui.painter().circle_filled(
        egui::pos2(knob_x, rect.center().y + 1.0),
        knob_r,
        egui::Color32::from_black_alpha(36),
    );
    ui.painter().circle_filled(
        egui::pos2(knob_x, rect.center().y),
        knob_r,
        if enabled {
            egui::Color32::WHITE
        } else {
            egui::Color32::from_white_alpha(150)
        },
    );
    focus_ring(ui.painter(), rect, 11.5, &resp, accent);
    if enabled && resp.clicked() {
        *on = !*on;
        return true;
    }
    false
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}

/// Settings row: label left, control right, inside a card group.
pub fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        crate::theme::label(ui, body(label));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            add(ui);
        });
    });
}

/// Round icon button with hover fill. Returns true when clicked.
#[allow(dead_code)]
pub fn icon_button(
    ui: &mut egui::Ui,
    glyph: crate::icons::Icon,
    diameter: f32,
    icon_size: f32,
    color: egui::Color32,
    hover_fill: egui::Color32,
) -> bool {
    let enabled = ui.is_enabled();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(diameter, diameter), egui::Sense::click());
    let resp = if enabled { pointer(resp) } else { resp };
    let (hover, press) = interaction(ui, &resp);
    if hover > 0.01 && enabled {
        ui.painter().circle_filled(
            rect.center(),
            diameter / 2.0 - press * 1.0,
            hover_fill.gamma_multiply(hover),
        );
    }
    let color = if enabled {
        color
    } else {
        color.gamma_multiply(0.4)
    };
    crate::icons::draw(ui.painter(), rect.center(), glyph, icon_size, color);
    if resp.has_focus() {
        ui.painter().circle_stroke(
            rect.center(),
            diameter / 2.0 + 1.5,
            egui::Stroke::new(1.5_f32, color.gamma_multiply(0.8)),
        );
    }
    enabled && resp.clicked()
}

/// One-line text that crops with an ellipsis instead of wrapping.
pub fn one_line(ui: &mut egui::Ui, text: egui::RichText, width: f32) {
    ui.add_sized(
        [width.max(20.0), 18.0],
        egui::Label::new(text).truncate().selectable(false),
    );
}

/// First line of a possibly multi-line string, whitespace collapsed.
pub fn preview_line(s: &str) -> String {
    s.lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// v19 accent picker choices (Settings > Appearance). The
/// chosen color overrides the style accent everywhere the
/// accent is used, on every style, and persists in config.
pub const ACCENTS: &[(&str, (u8, u8, u8))] = &[
    ("Sky", (56, 189, 248)),
    ("Blue", (59, 130, 246)),
    ("Violet", (167, 139, 250)),
    ("Pink", (244, 114, 182)),
    ("Red", (248, 113, 113)),
    ("Orange", (251, 146, 60)),
    ("Amber", (251, 191, 36)),
    ("Green", (74, 222, 128)),
    ("Teal", (45, 212, 191)),
    ("White", (245, 245, 245)),
];
