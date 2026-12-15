use egui::{RichText, Ui};

use crate::app::TrainerApp;
use crate::widgets;

pub fn show(app: &mut TrainerApp, ui: &mut Ui) {
    let s = app.summary().clone();
    let earned = s.badges.iter().filter(|b| b.earned_on.is_some()).count();
    ui.add_space(8.0);
    ui.label(crate::theme::title(ui, "Badges", 34.0));
    ui.label(RichText::new(format!("{earned} of {} earned", s.badges.len())).weak());
    ui.add_space(10.0);
    reward_track(ui, s.level);
    ui.add_space(14.0);
    ui.label(crate::theme::title(ui, "Badges", 22.0));
    widgets::card_rows(ui, &s.badges, 170.0, |ui, b| {
        widgets::card(ui, |ui| {
            ui.set_width(170.0);
            ui.set_min_height(130.0);
            if b.earned_on.is_none() {
                ui.set_opacity(0.4);
            }
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(widgets::icon_or_medal(ui, &b.info.icon)).size(40.0));
                ui.label(RichText::new(&b.info.title).strong());
                ui.label(RichText::new(&b.info.description).small());
                match b.earned_on {
                    Some(d) => {
                        ui.label(
                            RichText::new(format!("Earned {}", d.format("%b %d, %Y")))
                                .small()
                                .color(widgets::gold()),
                        );
                    }
                    None => {
                        ui.label(RichText::new("🔒 locked").small().weak());
                    }
                }
            });
        });
    });
}

/// Level milestones and what each unlocks, as a row of nodes on a line.
fn reward_track(ui: &mut Ui, level: u32) {
    use crate::theme::Accent;
    let mut stops: Vec<(u32, Vec<String>)> = Vec::new();
    let mut add = |lvl: u32, what: String| match stops.iter_mut().find(|(l, _)| *l == lvl) {
        Some((_, v)) => v.push(what),
        None => stops.push((lvl, vec![what])),
    };
    for (lvl, title) in qs_progress::levels::TITLES {
        // Long titles go on two lines so the end nodes stay readable.
        match title.rfind(' ').filter(|_| title.len() > 16) {
            Some(i) => {
                add(*lvl, title[..i].to_string());
                add(*lvl, title[i + 1..].to_string());
            }
            None => add(*lvl, title.to_string()),
        }
    }
    for a in Accent::ALL.iter().skip(1) {
        add(a.unlock_level(), format!("{} accent", a.name()));
    }
    stops.sort_by_key(|(l, _)| *l);

    widgets::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(crate::theme::title(ui, "Reward track", 22.0));
        ui.label(crate::theme::aside(
            ui,
            "Level up to earn new titles and accent colours.",
            15.0,
        ));
        ui.add_space(6.0);
        let width = ui.available_width();
        let n = stops.len();
        let h = 110.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, h), egui::Sense::hover());
        // Room at both ends for the longest title under the first/last node.
        let pad = 80.0;
        let gap = (width - 2.0 * pad) / (n.max(2) - 1) as f32;
        let x = |i: usize| rect.left() + pad + gap * i as f32;
        let y = rect.top() + 22.0;
        let p = ui.painter_at(rect.expand2(egui::vec2(14.0, 0.0)));
        for (i, pair) in stops.windows(2).enumerate() {
            let col = if pair[1].0 <= level {
                widgets::accent()
            } else {
                crate::theme::card_edge()
            };
            p.line_segment(
                [egui::pos2(x(i), y), egui::pos2(x(i + 1), y)],
                egui::Stroke::new(2.5, col),
            );
        }
        for (i, (lvl, what)) in stops.iter().enumerate() {
            let got = *lvl <= level;
            let c = egui::pos2(x(i), y);
            let fill = if got {
                widgets::accent()
            } else {
                ui.visuals().panel_fill
            };
            p.circle(c, 14.0, fill, egui::Stroke::new(2.0, widgets::accent()));
            p.text(
                c,
                egui::Align2::CENTER_CENTER,
                lvl.to_string(),
                crate::theme::serif_font(ui.ctx(), 15.0),
                if got {
                    crate::theme::on_fill()
                } else {
                    widgets::accent()
                },
            );
            for (k, w) in what.iter().enumerate() {
                p.text(
                    egui::pos2(c.x, y + 24.0 + k as f32 * 15.0),
                    egui::Align2::CENTER_TOP,
                    w,
                    egui::FontId::proportional(11.5),
                    if got {
                        ui.visuals().text_color()
                    } else {
                        widgets::muted()
                    },
                );
            }
        }
    });
}
