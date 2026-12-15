use egui::{RichText, Sense, Ui};

use crate::app::{Screen, StatusFilter, TrainerApp};
use crate::screens::module::lesson_row;
use crate::widgets;

pub fn show(app: &mut TrainerApp, ui: &mut Ui) {
    ui.add_space(8.0);
    ui.heading(RichText::new("Course map").size(24.0).strong());
    ui.label(
        RichText::new(format!(
            "{} lessons in {} modules. Pick a path, or jump into any module.",
            app.course.lessons.len(),
            app.course.modules.len()
        ))
        .weak(),
    );
    ui.add_space(8.0);

    ui.horizontal(|ui| {
        ui.label("Path:");
        for p in app.course.paths.clone() {
            let sel = app.settings.path == p.id;
            if ui
                .add(egui::Button::selectable(sel, &p.title))
                .on_hover_text(&p.description)
                .clicked()
            {
                app.settings.path = p.id.clone();
            }
        }
    });

    ui.horizontal(|ui| {
        let search = ui.add(
            egui::TextEdit::singleline(&mut app.ui.search)
                .hint_text("🔍 Search lessons, tools, modules…  (Ctrl+F)")
                .desired_width(320.0),
        );
        if app.ui.focus_search {
            search.request_focus();
            app.ui.focus_search = false;
        }
        egui::ComboBox::from_id_salt("status-filter")
            .selected_text(match app.ui.filter {
                StatusFilter::All => "All lessons",
                StatusFilter::NotStarted => "Not started",
                StatusFilter::InProgress => "In progress",
                StatusFilter::Done => "Done",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut app.ui.filter, StatusFilter::All, "All lessons");
                ui.selectable_value(&mut app.ui.filter, StatusFilter::NotStarted, "Not started");
                ui.selectable_value(&mut app.ui.filter, StatusFilter::InProgress, "In progress");
                ui.selectable_value(&mut app.ui.filter, StatusFilter::Done, "Done");
            });
        if !app.ui.search.is_empty() && ui.button("Clear").clicked() {
            app.ui.search.clear();
        }
    });
    ui.add_space(8.0);

    if !app.ui.search.trim().is_empty() || app.ui.filter != StatusFilter::All {
        let slugs: Vec<String> = if app.ui.search.trim().is_empty() {
            app.course.lessons.iter().map(|l| l.slug.clone()).collect()
        } else {
            app.course
                .search(&app.ui.search)
                .into_iter()
                .map(|l| l.slug.clone())
                .collect()
        };
        let slugs: Vec<String> = slugs
            .into_iter()
            .filter(|s| matches_filter(app, s))
            .collect();
        ui.label(RichText::new(format!("{} lessons found", slugs.len())).weak());
        for slug in slugs {
            lesson_row(app, ui, &slug, true);
        }
        return;
    }

    let path_lessons = app
        .course
        .path(&app.settings.path)
        .map(|p| p.lessons.clone())
        .unwrap_or_default();
    let card_w = 205.0;
    let modules = app.course.modules.clone();
    widgets::card_rows(ui, &modules, card_w, |ui, m| {
        {
            let (done, total) = app.module_progress(&m.id);
            let minutes = app.course.module_minutes(&m.id);
            let samples: std::collections::BTreeSet<String> = app
                .course
                .lessons_in(&m.id)
                .flat_map(|l| l.samples.iter().cloned())
                .collect();
            let on_path = app
                .course
                .lessons_in(&m.id)
                .any(|l| path_lessons.contains(&l.slug));
            let resp = widgets::card(ui, |ui| {
                ui.set_width(card_w);
                ui.set_min_height(84.0);
                if !on_path {
                    ui.set_opacity(0.55);
                }
                ui.horizontal(|ui| {
                    let frac = if total == 0 {
                        0.0
                    } else {
                        done as f32 / total as f32
                    };
                    widgets::progress_ring(ui, frac, 64.0, &format!("{done}/{total}"));
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("Module {}", m.number)).small().weak());
                        ui.label(RichText::new(&m.title).strong().size(15.0));
                        ui.label(
                            RichText::new(format!(
                                "{total} lessons · {}",
                                if minutes == 0 {
                                    "length varies".to_string()
                                } else {
                                    widgets::minutes_label(minutes)
                                }
                            ))
                            .small(),
                        );
                        if !samples.is_empty() {
                            ui.label(
                                RichText::new(format!("📦 {} sample files", samples.len())).small(),
                            );
                        }
                    });
                });
            })
            .response
            .interact(Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                app.go(Screen::Module(m.id.clone()));
            }
        }
    });
}

fn matches_filter(app: &TrainerApp, slug: &str) -> bool {
    let p = app.progress.lesson(slug);
    match app.ui.filter {
        StatusFilter::All => true,
        StatusFilter::Done => p.completed,
        StatusFilter::InProgress => {
            !p.completed && (!p.steps_checked.is_empty() || !p.quiz.is_empty())
        }
        StatusFilter::NotStarted => !p.completed && p.steps_checked.is_empty() && p.quiz.is_empty(),
    }
}
