//! Small drawing helpers shared by the screens.

use std::f32::consts::TAU;

use egui::{Color32, Pos2, Response, RichText, Sense, Stroke, Ui, Vec2};

use crate::backend::{ContentStatus, DownloadState, Summary};

pub const ACCENT: Color32 = Color32::from_rgb(0x2E, 0x8B, 0xF0);
pub const GOOD: Color32 = Color32::from_rgb(0x3D, 0xC1, 0x6B);
pub const WARN: Color32 = Color32::from_rgb(0xFF, 0xB0, 0x20);
pub const BAD: Color32 = Color32::from_rgb(0xF2, 0x55, 0x55);
pub const FLAME: Color32 = Color32::from_rgb(0xFF, 0x7A, 0x1A);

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
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::hover());
    let painter = ui.painter_at(rect.expand(2.0));
    let c = rect.center();
    let r = diameter * 0.5 - 4.0;
    let track = ui.visuals().widgets.noninteractive.bg_stroke.color;
    painter.circle_stroke(c, r, Stroke::new(6.0, track));
    let f = fraction.clamp(0.0, 1.0);
    if f > 0.0 {
        let n = (64.0 * f).ceil().max(2.0) as usize;
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let a = -TAU / 4.0 + TAU * f * i as f32 / n as f32;
                c + Vec2::new(a.cos(), a.sin()) * r
            })
            .collect();
        let col = if f >= 1.0 { GOOD } else { ACCENT };
        painter.add(egui::Shape::line(pts, Stroke::new(6.0, col)));
    }
    painter.text(
        c,
        egui::Align2::CENTER_CENTER,
        center_text,
        egui::FontId::proportional(diameter * 0.22),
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
                .fill(ACCENT)
                .text(format!("{} / {} XP", s.xp_into_level, s.xp_for_next_level)),
        );
    });
}

pub fn streak_label(ui: &mut Ui, days: u32) -> Response {
    let col = if days > 0 {
        FLAME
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
        ContentStatus::Draft => chip(ui, "draft", WARN),
        ContentStatus::Verified => chip(ui, "verified", GOOD),
    };
}

pub fn download_chip(ui: &mut Ui, state: &DownloadState) {
    match state {
        DownloadState::NotStarted => chip(ui, "⬇ not downloaded", Color32::GRAY),
        DownloadState::Queued => chip(ui, "⏳ queued", WARN),
        DownloadState::Downloading { fraction } => {
            chip(ui, &format!("⬇ {:.0}%", fraction * 100.0), ACCENT)
        }
        DownloadState::Ready { .. } => chip(ui, "✔ files ready", GOOD),
        DownloadState::Failed { .. } => chip(ui, "⚠ download failed", BAD),
    };
}

/// A rounded card frame.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    egui::Frame::group(ui.style())
        .corner_radius(10.0)
        .inner_margin(egui::Margin::same(12))
        .fill(ui.visuals().faint_bg_color)
        .show(ui, |ui| ui.vertical(add).inner)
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
