use egui::{RichText, Ui};

use crate::app::{Screen, TrainerApp};
use crate::widgets;

pub fn show(app: &mut TrainerApp, ui: &mut Ui) {
    let s = app.summary().clone();
    ui.add_space(8.0);
    ui.heading(
        RichText::new("Welcome back, reverse engineer!")
            .size(26.0)
            .strong(),
    );
    ui.label(
        RichText::new("Learn QUICKSURFACE one lesson at a time: watch, follow the steps, earn XP.")
            .weak(),
    );
    ui.add_space(12.0);

    ui.horizontal_wrapped(|ui| {
        widgets::card(ui, |ui| {
            ui.set_min_size(egui::vec2(260.0, 90.0));
            widgets::xp_bar(ui, &s, 240.0);
            ui.label(RichText::new(format!("{} XP in total", s.xp)).weak());
        });
        widgets::card(ui, |ui| {
            ui.set_min_size(egui::vec2(160.0, 90.0));
            ui.label(RichText::new("Study streak").weak());
            ui.label(
                RichText::new(format!("🔥 {} days", s.streak_days))
                    .size(24.0)
                    .color(widgets::FLAME)
                    .strong(),
            );
            ui.label(RichText::new(format!("Best: {} days", s.best_streak)).weak());
        });
        widgets::card(ui, |ui| {
            ui.set_min_size(egui::vec2(160.0, 90.0));
            ui.label(RichText::new("Lessons done").weak());
            ui.label(
                RichText::new(format!(
                    "{} / {}",
                    s.lessons_completed,
                    app.course.lessons.len()
                ))
                .size(24.0)
                .strong(),
            );
            let earned = s.badges.iter().filter(|b| b.earned_on.is_some()).count();
            ui.label(RichText::new(format!("{earned} badges earned")).weak());
        });
    });

    ui.add_space(12.0);
    widgets::card(ui, |ui| {
        ui.set_width(ui.available_width());
        match app.continue_target() {
            Some(slug) => {
                let lesson = app.course.lesson(&slug).cloned();
                if let Some(l) = lesson {
                    let module = app
                        .course
                        .module(&l.module)
                        .map(|m| m.title.clone())
                        .unwrap_or_default();
                    ui.label(RichText::new("Up next").weak());
                    ui.label(RichText::new(&l.title).size(20.0).strong());
                    ui.label(format!("{module} · {}", widgets::minutes_label(l.minutes)));
                    ui.label(RichText::new(&l.summary).weak());
                    ui.add_space(6.0);
                    let b = egui::Button::new(RichText::new("▶  Continue").size(17.0).strong())
                        .fill(widgets::ACCENT)
                        .min_size(egui::vec2(160.0, 36.0));
                    if ui.add(b).clicked() {
                        app.go(Screen::Lesson(slug));
                    }
                }
            }
            None => {
                ui.label(
                    RichText::new("🎉 You finished this path!")
                        .size(20.0)
                        .strong(),
                );
                if ui.button("Pick another path").clicked() {
                    app.go(Screen::Map);
                }
            }
        }
    });

    ui.add_space(12.0);
    ui.label(RichText::new("Your path").strong());
    let paths = app.course.paths.clone();
    for p in &paths {
        let done = p
            .lessons
            .iter()
            .filter(|s| app.progress.lesson(s).completed)
            .count();
        let total = p.lessons.len().max(1);
        ui.horizontal(|ui| {
            let selected = app.settings.path == p.id;
            if ui
                .add(egui::Button::selectable(selected, &p.title).min_size(egui::vec2(140.0, 0.0)))
                .on_hover_text(&p.description)
                .clicked()
            {
                app.settings.path = p.id.clone();
            }
            ui.add(
                egui::ProgressBar::new(done as f32 / total as f32)
                    .desired_width(260.0)
                    .text(format!("{done} / {} lessons", p.lessons.len())),
            );
        });
    }

    let recent: Vec<_> = s.badges.iter().filter(|b| b.earned_on.is_some()).collect();
    if !recent.is_empty() {
        ui.add_space(12.0);
        ui.label(RichText::new("Badges").strong());
        ui.horizontal_wrapped(|ui| {
            for b in recent {
                ui.label(RichText::new(widgets::icon_or_medal(ui, &b.info.icon)).size(26.0))
                    .on_hover_text(format!("{}: {}", b.info.title, b.info.description));
            }
        });
    }
}
