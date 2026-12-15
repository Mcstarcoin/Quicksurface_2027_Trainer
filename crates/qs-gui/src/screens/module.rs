use egui::{RichText, Sense, Ui};

use crate::app::{Screen, TrainerApp};
use crate::widgets;

pub fn show(app: &mut TrainerApp, ui: &mut Ui, id: &str) {
    let Some(m) = app.course.module(id).cloned() else {
        ui.label("This module does not exist.");
        return;
    };
    ui.add_space(8.0);
    if ui.link("⬅ Course map").clicked() {
        app.go(Screen::Map);
    }
    let (done, total) = app.module_progress(id);
    ui.horizontal(|ui| {
        let frac = if total == 0 {
            0.0
        } else {
            done as f32 / total as f32
        };
        widgets::progress_ring(ui, frac, 72.0, &format!("{:.0}%", frac * 100.0));
        ui.vertical(|ui| {
            ui.label(RichText::new(format!("Module {}", m.number)).weak());
            ui.label(crate::theme::title(ui, m.title.clone(), 32.0));
            ui.label(format!(
                "{done} of {total} lessons done · {}",
                widgets::minutes_label(app.course.module_minutes(id))
            ));
        });
    });

    let samples: Vec<String> = {
        let mut v: Vec<String> = app
            .course
            .lessons_in(id)
            .flat_map(|l| l.samples.iter().cloned())
            .collect();
        v.sort();
        v.dedup();
        v
    };
    if !samples.is_empty() {
        let ready = samples
            .iter()
            .filter(|s| app.downloads.state(s).is_ready())
            .count();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    ready < samples.len(),
                    egui::Button::new("⬇  Download all sample files"),
                )
                .clicked()
            {
                for s in &samples {
                    app.downloads.ensure(s);
                }
            }
            ui.label(RichText::new(format!("{ready} of {} ready", samples.len())).weak());
        });
    }
    ui.add_space(10.0);

    let slugs: Vec<String> = app.course.lessons_in(id).map(|l| l.slug.clone()).collect();
    for slug in slugs {
        lesson_row(app, ui, &slug, false);
    }
}

/// One clickable lesson line, shared by the module page and search results.
pub fn lesson_row(app: &mut TrainerApp, ui: &mut Ui, slug: &str, show_module: bool) {
    let Some(l) = app.course.lesson(slug).cloned() else {
        return;
    };
    let p = app.progress.lesson(slug);
    let dl = app.lesson_download_state(slug);
    let module_title = app
        .course
        .module(&l.module)
        .map(|m| m.title.clone())
        .unwrap_or_default();
    let resp = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(8, 6))
        .corner_radius(10.0)
        .fill(crate::theme::card_fill())
        .stroke(egui::Stroke::new(1.0, crate::theme::card_edge()))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon, col) = if p.completed {
                    ("✔", widgets::good())
                } else if !p.steps_checked.is_empty() {
                    ("◑", widgets::accent())
                } else {
                    ("○", ui.visuals().weak_text_color())
                };
                ui.label(RichText::new(icon).size(18.0).color(col));
                ui.vertical(|ui| {
                    ui.label(RichText::new(&l.title).strong());
                    ui.horizontal(|ui| {
                        if show_module {
                            ui.label(RichText::new(&module_title).small().weak());
                        }
                        ui.label(
                            RichText::new(widgets::minutes_label(l.minutes))
                                .small()
                                .weak(),
                        );
                        ui.label(RichText::new(l.difficulty.label()).small().weak());
                        widgets::status_chip(ui, l.status);
                        if p.completed {
                            widgets::stars(ui, p.stars(l.steps.len()), 13.0);
                        }
                        if let Some(s) = &dl {
                            widgets::download_chip(ui, s);
                        } else if !l.builtin_example.is_empty() {
                            widgets::chip(ui, "built-in example", widgets::accent());
                        }
                    });
                });
            });
        })
        .response
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        app.go(Screen::Lesson(slug.to_string()));
    }
    ui.add_space(2.0);
}
