//! Small drawing helpers shared by the screens.

use std::f32::consts::TAU;

use egui::{Color32, Pos2, Response, RichText, Sense, Stroke, Ui, Vec2};

use crate::backend::{ContentStatus, DownloadState, Summary};

use crate::theme;
pub use crate::theme::{accent, bad, flame, gold, good, muted, warn};

/// The badge icon if the bundled fonts can draw it, else a medal.
pub fn icon_or_medal(ui: &Ui, icon: &str) -> String {
    let icon: String = icon.chars().filter(|c| *c != '\u{FE0F}').collect();
    let ok = !icon.is_empty()
        && ui
            .ctx()
            .fonts_mut(|f| f.has_glyphs(&egui::FontId::proportional(20.0), &icon));
    if ok {
        icon
    } else {
        "🏅".into()
    }
}

/// A circular progress ring with text in the middle.
pub fn progress_ring(ui: &mut Ui, fraction: f32, diameter: f32, center_text: &str) -> Response {
    let col = if fraction >= 1.0 { good() } else { accent() };
    ring(ui, fraction, diameter, center_text, col)
}

/// A ring in a chosen colour, with serif text in the middle.
pub fn ring(
    ui: &mut Ui,
    fraction: f32,
    diameter: f32,
    center_text: &str,
    col: Color32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::hover());
    let painter = ui.painter_at(rect.expand(2.0));
    let c = rect.center();
    let thick = (diameter * 0.09).clamp(4.0, 8.0);
    let r = diameter * 0.5 - thick * 0.5 - 1.0;
    let track = theme::card_edge();
    painter.circle_stroke(c, r, Stroke::new(thick, track));
    let f = fraction.clamp(0.0, 1.0);
    if f > 0.0 {
        let n = (64.0 * f).ceil().max(2.0) as usize;
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let a = -TAU / 4.0 + TAU * f * i as f32 / n as f32;
                c + Vec2::new(a.cos(), a.sin()) * r
            })
            .collect();
        painter.add(egui::Shape::line(pts, Stroke::new(thick, col)));
    }
    painter.text(
        c,
        egui::Align2::CENTER_CENTER,
        center_text,
        theme::serif_font(ui.ctx(), diameter * 0.24),
        ui.visuals().text_color(),
    );
    resp
}

/// Level, title and a bar to the next level.
pub fn xp_bar(ui: &mut Ui, s: &Summary, width: f32) {
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Level {}", s.level)).strong());
            ui.label(RichText::new(&s.level_title).weak());
        });
        ui.add(
            egui::ProgressBar::new(s.level_fraction())
                .desired_width(width)
                .fill(accent())
                .corner_radius(6.0)
                .text(format!("{} / {} XP", s.xp_into_level, s.xp_for_next_level)),
        );
    });
}

pub fn streak_label(ui: &mut Ui, days: u32) -> Response {
    let col = if days > 0 {
        flame()
    } else {
        ui.visuals().weak_text_color()
    };
    ui.label(RichText::new(format!("🔥 {days}")).color(col).strong())
        .on_hover_text(format!("{days}-day study streak"))
}

pub fn chip(ui: &mut Ui, text: &str, color: Color32) -> Response {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.18))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| ui.label(RichText::new(text).small().color(color)))
        .response
}

pub fn status_chip(ui: &mut Ui, status: ContentStatus) {
    match status {
        ContentStatus::Stub => chip(ui, "steps coming", Color32::GRAY),
        ContentStatus::Draft => chip(ui, "draft", warn()),
        ContentStatus::Verified => chip(ui, "verified", good()),
    };
}

pub fn download_chip(ui: &mut Ui, state: &DownloadState) {
    match state {
        DownloadState::NotStarted => chip(ui, "⬇ not downloaded", Color32::GRAY),
        DownloadState::Queued => chip(ui, "⏳ queued", warn()),
        DownloadState::Downloading { fraction } => {
            chip(ui, &format!("⬇ {:.0}%", fraction * 100.0), accent())
        }
        DownloadState::Ready { .. } => chip(ui, "✔ files ready", good()),
        DownloadState::Failed { .. } => chip(ui, "⚠ download failed", bad()),
    };
}

/// A rounded card frame.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    egui::Frame::new()
        .corner_radius(12.0)
        .inner_margin(egui::Margin::same(14))
        .fill(theme::card_fill())
        .stroke(Stroke::new(1.0, theme::card_edge()))
        .show(ui, |ui| ui.vertical(add).inner)
}

/// A card with a coloured bar down its left edge.
pub fn accent_card<R>(
    ui: &mut Ui,
    color: Color32,
    add: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let r = card(ui, add);
    let rect = r.response.rect;
    let bar = egui::Rect::from_min_max(
        rect.left_top() + Vec2::new(1.0, 10.0),
        egui::pos2(rect.left() + 4.0, rect.bottom() - 10.0),
    );
    ui.painter().rect_filled(bar, 2.0, color);
    r
}

/// SMALL CAPS-style label used above sections ("STEP 3 OF 8").
pub fn kicker(ui: &mut Ui, text: &str, color: Color32) -> Response {
    ui.label(
        RichText::new(text.to_uppercase())
            .size(11.5)
            .strong()
            .color(color)
            .extra_letter_spacing(1.5),
    )
}

/// A big filled call-to-action button.
pub fn primary_button(text: &str, fill: Color32) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(text.to_string())
            .size(16.0)
            .strong()
            .color(theme::on_fill()),
    )
    .fill(fill)
    .corner_radius(10.0)
    .min_size(egui::vec2(180.0, 38.0))
}

/// Three stars, `n` of them lit.
pub fn stars(ui: &mut Ui, n: u8, size: f32) -> Response {
    let text: String = (0..3).map(|i| if i < n { '★' } else { '☆' }).collect();
    let col = if n > 0 { gold() } else { muted() };
    ui.label(RichText::new(text).size(size).color(col))
        .on_hover_text(match n {
            0 => "Not finished yet",
            1 => "★ Finished",
            2 => "★★ Finished with every step ticked",
            _ => "★★★ Flawless: every step and every quiz answer right first time",
        })
}

/// Lay out items as rows of fixed-width cards that fit the available width.
pub fn card_rows<T>(ui: &mut Ui, items: &[T], card_width: f32, mut add: impl FnMut(&mut Ui, &T)) {
    // Card width plus frame margins and spacing.
    let slot = card_width + 24.0 + ui.spacing().item_spacing.x + 2.0;
    let cols = ((ui.available_width() / slot).floor() as usize).max(1);
    for row in items.chunks(cols) {
        ui.horizontal_top(|ui| {
            for item in row {
                add(ui, item);
            }
        });
    }
}

pub fn minutes_label(minutes: u32) -> String {
    if minutes == 0 {
        "length not stated".into()
    } else if minutes >= 60 {
        format!("{} h {:02} min", minutes / 60, minutes % 60)
    } else {
        format!("{minutes} min")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minutes() {
        assert_eq!(minutes_label(0), "length not stated");
        assert_eq!(minutes_label(5), "5 min");
        assert_eq!(minutes_label(108), "1 h 48 min");
    }
}
