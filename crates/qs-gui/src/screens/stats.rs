use chrono::{Datelike, Duration, Local, NaiveDate};
use egui::{Color32, Rect, RichText, Sense, Ui, Vec2};

use crate::app::TrainerApp;
use crate::widgets;

pub fn show(app: &mut TrainerApp, ui: &mut Ui) {
    let s = app.summary().clone();
    let today = Local::now().date_naive();
    ui.add_space(8.0);
    ui.heading(RichText::new("Your stats").size(24.0).strong());
    ui.add_space(8.0);

    ui.horizontal_wrapped(|ui| {
        let tile = |ui: &mut Ui, label: &str, value: String| {
            widgets::card(ui, |ui| {
                ui.set_min_size(egui::vec2(130.0, 60.0));
                ui.label(RichText::new(label).weak());
                ui.label(RichText::new(value).size(22.0).strong());
            });
        };
        tile(ui, "Total XP", s.xp.to_string());
        tile(ui, "Level", format!("{} · {}", s.level, s.level_title));
        tile(
            ui,
            "Lessons done",
            format!("{} / {}", s.lessons_completed, app.course.lessons.len()),
        );
        let watched: u32 = app
            .course
            .lessons
            .iter()
            .filter(|l| app.progress.lesson(&l.slug).completed)
            .map(|l| l.minutes)
            .sum();
        tile(ui, "Video minutes done", watched.to_string());
        tile(
            ui,
            "Time in app",
            widgets::minutes_label(s.minutes_in_app).replace("length not stated", "0 min"),
        );
        tile(ui, "Best streak", format!("{} days", s.best_streak));
    });

    ui.add_space(12.0);
    ui.label(RichText::new("XP, last 30 days").strong());
    xp_chart(ui, &s.xp_by_day, today);

    ui.add_space(12.0);
    ui.label(RichText::new("Study days, last 20 weeks").strong());
    heatmap(ui, &s.study_days, today);

    ui.add_space(12.0);
    ui.label(RichText::new("Modules").strong());
    egui::Grid::new("module-progress")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            for m in app.course.modules.clone() {
                let (done, total) = app.module_progress(&m.id);
                ui.label(format!("{}. {}", m.number, m.title));
                ui.add(
                    egui::ProgressBar::new(if total == 0 {
                        0.0
                    } else {
                        done as f32 / total as f32
                    })
                    .desired_width(240.0)
                    .text(format!("{done} / {total}")),
                );
                ui.end_row();
            }
        });
}

fn xp_chart(ui: &mut Ui, by_day: &std::collections::BTreeMap<NaiveDate, u32>, today: NaiveDate) {
    let days = 30;
    let values: Vec<(NaiveDate, u32)> = (0..days)
        .rev()
        .map(|i| {
            let d = today - Duration::days(i);
            (d, by_day.get(&d).copied().unwrap_or(0))
        })
        .collect();
    let max = values.iter().map(|v| v.1).max().unwrap_or(0).max(10) as f32;
    let size = Vec2::new(ui.available_width().min(640.0), 120.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, ui.visuals().faint_bg_color);
    let bar_w = rect.width() / days as f32;
    for (i, (d, v)) in values.iter().enumerate() {
        let h = (*v as f32 / max) * (rect.height() - 20.0);
        let x = rect.left() + i as f32 * bar_w;
        let bar = Rect::from_min_max(
            egui::pos2(x + 2.0, rect.bottom() - 4.0 - h),
            egui::pos2(x + bar_w - 2.0, rect.bottom() - 4.0),
        );
        if *v > 0 {
            painter.rect_filled(bar, 2.0, widgets::ACCENT);
        }
        let hit = Rect::from_min_max(
            egui::pos2(x, rect.top()),
            egui::pos2(x + bar_w, rect.bottom()),
        );
        ui.interact(hit, ui.scope_id().with(("xp-day", i)), Sense::hover())
            .on_hover_text(format!("{}: {v} XP", d.format("%b %d")));
    }
}

fn heatmap(ui: &mut Ui, days: &std::collections::BTreeSet<NaiveDate>, today: NaiveDate) {
    let weeks = 20;
    let cell = 14.0;
    let gap = 3.0;
    let size = Vec2::new(weeks as f32 * (cell + gap), 7.0 * (cell + gap));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    // Last column ends at this week's Sunday; rows are Monday..Sunday.
    let offset = today.weekday().num_days_from_monday() as i64;
    let start = today - Duration::days(offset + 7 * (weeks as i64 - 1));
    let empty = ui.visuals().widgets.inactive.bg_fill;
    for w in 0..weeks {
        for d in 0..7 {
            let date = start + Duration::days(w as i64 * 7 + d as i64);
            if date > today {
                continue;
            }
            let pos = rect.min + Vec2::new(w as f32 * (cell + gap), d as f32 * (cell + gap));
            let r = Rect::from_min_size(pos, Vec2::splat(cell));
            let col: Color32 = if days.contains(&date) {
                widgets::FLAME
            } else {
                empty
            };
            painter.rect_filled(r, 3.0, col);
        }
    }
}
