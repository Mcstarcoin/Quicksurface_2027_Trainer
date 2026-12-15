//! The look of the trainer: a dark "chalkboard" palette and serif headings
//! after the Manim colours used in 3Blue1Brown videos.
//!
//! Colours are read through small functions ([`accent`], [`good`], …) so the
//! light theme can use deeper shades of the same hues. The current mode and
//! accent live in atomics, set once per frame by [`apply`].

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;

use egui::{Color32, CornerRadius, FontFamily, FontId, RichText, Shadow, Stroke, Ui};
use serde::{Deserialize, Serialize};

/// Manim's named colours (the 3Blue1Brown palette).
pub mod manim {
    use egui::Color32;
    const fn hex(v: u32) -> Color32 {
        Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }
    pub const BLUE_C: Color32 = hex(0x58C4DD);
    pub const BLUE_D: Color32 = hex(0x29ABCA);
    pub const BLUE_E: Color32 = hex(0x1C758A);
    pub const TEAL_C: Color32 = hex(0x5CD0B3);
    pub const TEAL_E: Color32 = hex(0x49A88F);
    pub const GREEN_C: Color32 = hex(0x83C167);
    pub const GREEN_E: Color32 = hex(0x699C52);
    pub const YELLOW_C: Color32 = hex(0xF7D96F);
    pub const YELLOW_E: Color32 = hex(0xB8962E);
    pub const GOLD_C: Color32 = hex(0xF0AC5F);
    pub const GOLD_E: Color32 = hex(0xC78D46);
    pub const RED_C: Color32 = hex(0xFC6255);
    pub const RED_E: Color32 = hex(0xCF5044);
    pub const MAROON_C: Color32 = hex(0xC55F73);
    pub const MAROON_E: Color32 = hex(0x94424F);
    pub const PURPLE_C: Color32 = hex(0x9A72AC);
    pub const PURPLE_E: Color32 = hex(0x644172);
    pub const PINK: Color32 = hex(0xD147BD);
    pub const ORANGE: Color32 = hex(0xFF862F);
    pub const GREY_A: Color32 = hex(0xDDDDDD);
    pub const GREY_B: Color32 = hex(0xBBBBBB);
    pub const GREY_C: Color32 = hex(0x888888);
    pub const GREY_D: Color32 = hex(0x444444);
    pub const GREY_E: Color32 = hex(0x222222);
    /// Window background, a hair lighter than black like the videos.
    pub const BG: Color32 = hex(0x161616);
    pub const PANEL: Color32 = hex(0x101010);
    pub const CARD: Color32 = hex(0x1F1F1F);
    pub const CARD_EDGE: Color32 = hex(0x303030);
    /// Light theme paper.
    pub const PAPER: Color32 = hex(0xF6F4EF);
    pub const PAPER_PANEL: Color32 = hex(0xECE9E2);
    pub const PAPER_CARD: Color32 = hex(0xFFFFFF);
}

use manim::*;

/// Accent colours the learner can pick; the later ones unlock with levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Accent {
    #[default]
    Blue,
    Teal,
    Green,
    Gold,
    Purple,
    Maroon,
}

impl Accent {
    pub const ALL: [Accent; 6] = [
        Accent::Blue,
        Accent::Teal,
        Accent::Green,
        Accent::Gold,
        Accent::Purple,
        Accent::Maroon,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Accent::Blue => "Blue",
            Accent::Teal => "Teal",
            Accent::Green => "Green",
            Accent::Gold => "Gold",
            Accent::Purple => "Purple",
            Accent::Maroon => "Maroon",
        }
    }

    /// The level at which this accent unlocks.
    pub fn unlock_level(self) -> u32 {
        match self {
            Accent::Blue => 1,
            Accent::Teal => 2,
            Accent::Green => 3,
            Accent::Gold => 5,
            Accent::Purple => 7,
            Accent::Maroon => 9,
        }
    }

    pub fn color(self, dark: bool) -> Color32 {
        match (self, dark) {
            (Accent::Blue, true) => BLUE_C,
            (Accent::Blue, false) => BLUE_E,
            (Accent::Teal, true) => TEAL_C,
            (Accent::Teal, false) => TEAL_E,
            (Accent::Green, true) => GREEN_C,
            (Accent::Green, false) => GREEN_E,
            (Accent::Gold, true) => GOLD_C,
            (Accent::Gold, false) => GOLD_E,
            (Accent::Purple, true) => PURPLE_C,
            (Accent::Purple, false) => PURPLE_E,
            (Accent::Maroon, true) => MAROON_C,
            (Accent::Maroon, false) => MAROON_E,
        }
    }

    fn index(self) -> u8 {
        Accent::ALL.iter().position(|a| *a == self).unwrap_or(0) as u8
    }

    fn from_index(i: u8) -> Accent {
        Accent::ALL.get(i as usize).copied().unwrap_or_default()
    }
}

static DARK: AtomicBool = AtomicBool::new(true);
static ACCENT: AtomicU8 = AtomicU8::new(0);

pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

fn pick(dark: Color32, light: Color32) -> Color32 {
    if is_dark() {
        dark
    } else {
        light
    }
}

pub fn accent() -> Color32 {
    Accent::from_index(ACCENT.load(Ordering::Relaxed)).color(is_dark())
}
pub fn good() -> Color32 {
    pick(GREEN_C, GREEN_E)
}
pub fn warn() -> Color32 {
    pick(YELLOW_C, YELLOW_E)
}
pub fn bad() -> Color32 {
    pick(RED_C, RED_E)
}
pub fn flame() -> Color32 {
    pick(ORANGE, GOLD_E)
}
pub fn gold() -> Color32 {
    pick(GOLD_C, GOLD_E)
}
pub fn teal() -> Color32 {
    pick(TEAL_C, TEAL_E)
}
pub fn purple() -> Color32 {
    pick(PURPLE_C, PURPLE_E)
}
/// Text drawn on a filled accent or green button.
pub fn on_fill() -> Color32 {
    pick(Color32::from_rgb(0x10, 0x10, 0x10), Color32::WHITE)
}
pub fn card_fill() -> Color32 {
    pick(CARD, PAPER_CARD)
}
pub fn card_edge() -> Color32 {
    pick(CARD_EDGE, Color32::from_rgb(0xDD, 0xD8, 0xCE))
}
pub fn muted() -> Color32 {
    pick(GREY_C, Color32::from_rgb(0x77, 0x72, 0x6A))
}

// ---------------------------------------------------------------------------
// Fonts
// ---------------------------------------------------------------------------

const SERIF: &str = "cmu-serif-bold";
const SERIF_ITALIC: &str = "cmu-serif-italic";

pub fn serif_family() -> FontFamily {
    FontFamily::Name(SERIF.into())
}

pub fn italic_family() -> FontFamily {
    FontFamily::Name(SERIF_ITALIC.into())
}

/// Install Computer Modern (CMU Serif, SIL OFL) for headings. The fonts take
/// effect on the next frame; [`serif_ready`] tells when.
pub fn install_fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    defs.font_data.insert(
        SERIF.into(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/cmu-serif-700-roman.ttf"
        ))),
    );
    defs.font_data.insert(
        SERIF_ITALIC.into(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/cmu-serif-500-italic.ttf"
        ))),
    );
    let fallback = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (family, font) in [(SERIF, SERIF), (SERIF_ITALIC, SERIF_ITALIC)] {
        let mut list = vec![font.to_string()];
        list.extend(fallback.iter().cloned());
        defs.families.insert(FontFamily::Name(family.into()), list);
    }
    ctx.set_fonts(defs);
}

fn serif_ready(ctx: &egui::Context) -> bool {
    ctx.fonts(|f| f.definitions().families.contains_key(&serif_family()))
}

/// A serif heading in the Computer Modern face (sans until the font loads).
pub fn title(ui: &Ui, text: impl Into<String>, size: f32) -> RichText {
    let t = RichText::new(text).size(size);
    if serif_ready(ui.ctx()) {
        t.family(serif_family())
    } else {
        t.strong()
    }
}

/// An italic serif aside, like the captions in the videos.
pub fn aside(ui: &Ui, text: impl Into<String>, size: f32) -> RichText {
    let t = RichText::new(text).size(size).color(muted());
    if serif_ready(ui.ctx()) {
        t.family(italic_family())
    } else {
        t.italics()
    }
}

pub fn serif_font(ctx: &egui::Context, size: f32) -> FontId {
    if serif_ready(ctx) {
        FontId::new(size, serif_family())
    } else {
        FontId::proportional(size)
    }
}

// ---------------------------------------------------------------------------
// Visuals
// ---------------------------------------------------------------------------

fn visuals(dark: bool, accent: Accent) -> egui::Visuals {
    let acc = accent.color(dark);
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let (bg, card, edge, text, extreme) = if dark {
        (
            BG,
            CARD,
            CARD_EDGE,
            GREY_A,
            Color32::from_rgb(0x0B, 0x0B, 0x0B),
        )
    } else {
        (
            PAPER,
            PAPER_CARD,
            Color32::from_rgb(0xDD, 0xD8, 0xCE),
            Color32::from_rgb(0x22, 0x22, 0x22),
            Color32::WHITE,
        )
    };
    v.panel_fill = bg;
    v.window_fill = card;
    v.window_stroke = Stroke::new(1.0, edge);
    v.window_corner_radius = CornerRadius::same(14);
    v.window_shadow = Shadow {
        offset: [0, 8],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 160 } else { 50 }),
    };
    v.faint_bg_color = card;
    v.extreme_bg_color = extreme;
    v.hyperlink_color = acc;
    v.selection.bg_fill = acc.gamma_multiply(if dark { 0.35 } else { 0.25 });
    // Text on selections and progress bars stays a plain text colour.
    v.selection.stroke = Stroke::new(1.0, if dark { Color32::WHITE } else { Color32::BLACK });
    v.warn_fg_color = if dark { YELLOW_C } else { YELLOW_E };
    v.error_fg_color = if dark { RED_C } else { RED_E };

    let r = CornerRadius::same(8);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = card;
    w.noninteractive.weak_bg_fill = card;
    w.noninteractive.bg_stroke = Stroke::new(1.0, edge);
    w.noninteractive.fg_stroke = Stroke::new(1.0, text);
    w.noninteractive.corner_radius = r;
    let (idle, hover, press) = if dark {
        (
            Color32::from_rgb(0x2A, 0x2A, 0x2A),
            Color32::from_rgb(0x34, 0x34, 0x34),
            Color32::from_rgb(0x3C, 0x3C, 0x3C),
        )
    } else {
        (
            Color32::from_rgb(0xE8, 0xE4, 0xDC),
            Color32::from_rgb(0xDE, 0xD9, 0xCF),
            Color32::from_rgb(0xD2, 0xCC, 0xC0),
        )
    };
    w.inactive.bg_fill = idle;
    w.inactive.weak_bg_fill = idle;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0, text);
    w.inactive.corner_radius = r;
    w.hovered.bg_fill = hover;
    w.hovered.weak_bg_fill = hover;
    w.hovered.bg_stroke = Stroke::new(1.0, acc);
    w.hovered.fg_stroke = Stroke::new(1.5, text);
    w.hovered.corner_radius = r;
    w.active.bg_fill = press;
    w.active.weak_bg_fill = press;
    w.active.bg_stroke = Stroke::new(1.5, acc);
    w.active.fg_stroke = Stroke::new(2.0, text);
    w.active.corner_radius = r;
    w.open.bg_fill = hover;
    w.open.weak_bg_fill = hover;
    w.open.corner_radius = r;
    v
}

/// Side panel and top bar fill.
pub fn panel_fill() -> Color32 {
    pick(PANEL, PAPER_PANEL)
}

/// Set both light and dark visuals, spacing and text sizes.
pub fn apply(ctx: &egui::Context, accent: Accent) {
    ACCENT.store(accent.index(), Ordering::Relaxed);
    ctx.set_visuals_of(egui::Theme::Dark, visuals(true, accent));
    ctx.set_visuals_of(egui::Theme::Light, visuals(false, accent));
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 7.0);
        s.spacing.button_padding = egui::vec2(12.0, 5.0);
        s.spacing.interact_size.y = 24.0;
        use egui::TextStyle as T;
        s.text_styles.insert(T::Body, FontId::proportional(14.5));
        s.text_styles.insert(T::Button, FontId::proportional(14.5));
        s.text_styles.insert(T::Small, FontId::proportional(11.5));
        s.text_styles.insert(T::Heading, FontId::proportional(22.0));
        s.text_styles.insert(T::Monospace, FontId::monospace(13.0));
    });
}

/// Track the OS / chosen mode; call every frame.
pub fn sync_mode(ctx: &egui::Context) {
    DARK.store(ctx.global_style().visuals.dark_mode, Ordering::Relaxed);
}

// ---------------------------------------------------------------------------
// Background: a faint Manim-style number plane
// ---------------------------------------------------------------------------

/// Paint faint grid lines and axes behind a panel, like a Manim NumberPlane.
pub fn number_plane(ui: &Ui, rect: egui::Rect) {
    let painter = ui.painter_at(rect);
    let (minor, major) = if is_dark() {
        (BLUE_E.gamma_multiply(0.10), BLUE_D.gamma_multiply(0.16))
    } else {
        (BLUE_E.gamma_multiply(0.05), BLUE_E.gamma_multiply(0.10))
    };
    let step = 48.0;
    let origin = rect.center();
    let n_x = (rect.width() / step / 2.0).ceil() as i32 + 1;
    let n_y = (rect.height() / step / 2.0).ceil() as i32 + 1;
    for i in -n_x..=n_x {
        let x = origin.x + i as f32 * step;
        let col = if i == 0 { major } else { minor };
        painter.vline(x, rect.y_range(), Stroke::new(1.0, col));
    }
    for j in -n_y..=n_y {
        let y = origin.y + j as f32 * step;
        let col = if j == 0 { major } else { minor };
        painter.hline(rect.x_range(), y, Stroke::new(1.0, col));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_unlock_in_order() {
        let levels: Vec<u32> = Accent::ALL.iter().map(|a| a.unlock_level()).collect();
        let mut sorted = levels.clone();
        sorted.sort();
        assert_eq!(levels, sorted);
        assert_eq!(Accent::ALL[0].unlock_level(), 1);
        for a in Accent::ALL {
            assert_eq!(Accent::from_index(a.index()), a);
        }
    }
}
