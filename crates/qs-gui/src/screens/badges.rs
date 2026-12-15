use egui::{RichText, Ui};

use crate::app::TrainerApp;
use crate::widgets;

pub fn show(app: &mut TrainerApp, ui: &mut Ui) {
    let s = app.summary().clone();
    let earned = s.badges.iter().filter(|b| b.earned_on.is_some()).count();
    ui.add_space(8.0);
    ui.heading(RichText::new("Badges").size(24.0).strong());
    ui.label(RichText::new(format!("{earned} of {} earned", s.badges.len())).weak());
    ui.add_space(10.0);
    widgets::card_rows(ui, &s.badges, 170.0, |ui, b| {
        {
            widgets::card(ui, |ui| {
                ui.set_width(170.0);
                ui.set_min_height(130.0);
                if b.earned_on.is_none() {
                    ui.set_opacity(0.4);
                }
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(&b.info.icon).size(40.0));
                    ui.label(RichText::new(&b.info.title).strong());
                    ui.label(RichText::new(&b.info.description).small());
                    match b.earned_on {
                        Some(d) => {
                            ui.label(
                                RichText::new(format!("Earned {}", d.format("%b %d, %Y")))
                                    .small()
                                    .color(widgets::GOOD),
                            );
                        }
                        None => {
                            ui.label(RichText::new("🔒 locked").small().weak());
                        }
                    }
                });
            });
        }
    });
}
