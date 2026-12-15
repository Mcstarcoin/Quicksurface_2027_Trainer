use egui::{RichText, Ui};

use crate::app::{Screen, TrainerApp};
use crate::backend::Summary;
use crate::theme::{self, Accent};
use crate::widgets;

pub fn show(app: &mut TrainerApp, ui: &mut Ui) {
    let s = app.summary().clone();
    ui.add_space(10.0);
    ui.label(theme::title(ui, "Welcome back, reverse engineer", 36.0));
    ui.label(theme::aside(
        ui,
        "Watch, follow the steps, earn XP. One lesson at a time.",
        17.0,
    ));
    ui.add_space(16.0);

    // ----- the four dials -------------------------------------------------
    let (today, goal) = app.daily_goal();
    let total = app.course.lessons.len();
    let gap = ui.spacing().item_spacing.x;
    let avail = ui.available_width();
    let cols = if avail >= 4.0 * 230.0 { 4 } else { 2 };
    // Card content width: share the row, minus frame margins and gaps.
    let w = ((avail - gap * (cols - 1) as f32) / cols as f32 - 30.0).clamp(170.0, 300.0);
    for row in (0..4).collect::<Vec<_>>().chunks(cols) {
        ui.horizontal(|ui| {
            for k in row {
                widgets::card(ui, |ui| {
                    ui.set_width(w);
                    ui.set_min_height(76.0);
                    ui.horizontal(|ui| dial(ui, *k, &s, today, goal, total));
                });
            }
        });
    }

    // ----- up next --------------------------------------------------------
    ui.add_space(16.0);
    widgets::accent_card(ui, widgets::accent(), |ui| {
        ui.set_width(ui.available_width().min(900.0));
        match app.continue_target() {
            Some(slug) => {
                let lesson = app.course.lesson(&slug).cloned();
                if let Some(l) = lesson {
                    let module = app
                        .course
                        .module(&l.module)
                        .map(|m| m.title.clone())
                        .unwrap_or_default();
                    let p = app.progress.lesson(&slug);
                    widgets::kicker(ui, "Up next", widgets::accent());
                    ui.label(theme::title(ui, l.title.clone(), 26.0));
                    ui.label(
                        RichText::new(format!(
                            "{module}  ·  {}  ·  {}",
                            widgets::minutes_label(l.minutes),
                            l.difficulty.label()
                        ))
                        .color(widgets::muted()),
                    );
                    if !l.summary.is_empty() {
                        ui.label(theme::aside(ui, l.summary.clone(), 15.5));
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let label = if p.steps_checked.is_empty() {
                            "▶  Start lesson"
                        } else {
                            "▶  Continue"
                        };
                        if ui
                            .add(widgets::primary_button(label, widgets::accent()))
                            .clicked()
                        {
                            app.go(Screen::Lesson(slug.clone()));
                        }
                        if !l.steps.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "{} steps · up to +{} XP",
                                    l.steps.len(),
                                    l.steps.len() as u64 * qs_progress::event::XP_STEP
                                        + qs_progress::event::XP_LESSON
                                        + l.quiz.len() as u64 * qs_progress::event::XP_QUIZ
                                        + qs_progress::event::XP_PERFECT
                                ))
                                .color(widgets::gold()),
                            );
                        }
                    });
                }
            }
            None => {
                ui.label(theme::title(ui, "🎉 You finished this path!", 24.0));
                if ui.button("Pick another path").clicked() {
                    app.go(Screen::Map);
                }
            }
        }
    });

    // ----- next rewards ---------------------------------------------------
    ui.add_space(16.0);
    ui.label(theme::title(ui, "Coming up", 22.0));
    ui.horizontal_wrapped(|ui| {
        let next_title = qs_progress::levels::TITLES
            .iter()
            .find(|(lvl, _)| *lvl > s.level)
            .copied();
        if let Some((lvl, title)) = next_title {
            teaser(
                ui,
                "🎓",
                &format!("Level {lvl}"),
                &format!("Title: {title}"),
            );
        }
        if let Some(a) = Accent::ALL
            .iter()
            .find(|a| a.unlock_level() > s.level)
            .copied()
        {
            teaser(
                ui,
                "🎨",
                &format!("Level {}", a.unlock_level()),
                &format!("{} accent colour", a.name()),
            );
        }
        if let Some(b) = s.badges.iter().find(|b| b.earned_on.is_none()) {
            teaser(
                ui,
                &widgets::icon_or_medal(ui, &b.info.icon),
                &b.info.title,
                &b.info.description,
            );
        }
    });

    // ----- paths ----------------------------------------------------------
    ui.add_space(16.0);
    ui.label(theme::title(ui, "Your path", 22.0));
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
                .add(egui::Button::selectable(selected, &p.title).min_size(egui::vec2(150.0, 0.0)))
                .on_hover_text(&p.description)
                .clicked()
            {
                app.settings.path = p.id.clone();
            }
            ui.add(
                egui::ProgressBar::new(done as f32 / total as f32)
                    .desired_width(280.0)
                    .fill(if selected {
                        widgets::accent()
                    } else {
                        widgets::muted()
                    })
                    .corner_radius(6.0)
                    .text(format!("{done} / {} lessons", p.lessons.len())),
            );
        });
    }

    let recent: Vec<_> = s.badges.iter().filter(|b| b.earned_on.is_some()).collect();
    if !recent.is_empty() {
        ui.add_space(16.0);
        ui.label(theme::title(ui, "Badges", 22.0));
        ui.horizontal_wrapped(|ui| {
            for b in recent {
                ui.label(RichText::new(widgets::icon_or_medal(ui, &b.info.icon)).size(28.0))
                    .on_hover_text(format!("{}: {}", b.info.title, b.info.description));
            }
        });
    }
    ui.add_space(20.0);
}

/// What goes in each of the four dials at the top of the home screen.
fn dial(ui: &mut Ui, k: usize, s: &Summary, today: u32, goal: u32, total: usize) {
    let small = |t: String| RichText::new(t).small().color(widgets::muted());
    match k {
        0 => {
            let level = s.level.to_string();
            widgets::ring(ui, s.level_fraction(), 68.0, &level, widgets::accent());
            ui.vertical(|ui| {
                widgets::kicker(ui, "Level", widgets::accent());
                ui.label(theme::title(ui, s.level_title.clone(), 17.0));
                ui.label(small(format!(
                    "{} / {} XP to level {}",
                    s.xp_into_level,
                    s.xp_for_next_level,
                    s.level + 1
                )));
            });
        }
        1 => {
            let frac = today as f32 / goal.max(1) as f32;
            let col = if frac >= 1.0 {
                widgets::good()
            } else {
                widgets::gold()
            };
            let pct = format!("{:.0}%", frac.min(1.0) * 100.0);
            widgets::ring(ui, frac, 68.0, &pct, col);
            ui.vertical(|ui| {
                widgets::kicker(ui, "Daily goal", col);
                ui.label(theme::title(ui, format!("{today} / {goal} XP"), 17.0));
                ui.label(small(if frac >= 1.0 {
                    "Done for today. Nice!".to_string()
                } else {
                    format!("+{} XP bonus when full", qs_progress::event::XP_DAILY_GOAL)
                }));
            });
        }
        2 => {
            ui.add_sized(
                egui::vec2(68.0, 68.0),
                egui::Label::new(RichText::new("🔥").size(40.0).color(widgets::flame())),
            );
            ui.vertical(|ui| {
                widgets::kicker(ui, "Streak", widgets::flame());
                let days = s.streak_days;
                let plural = if days == 1 { "" } else { "s" };
                ui.label(theme::title(ui, format!("{days} day{plural}"), 17.0));
                ui.label(small(format!("Best: {} days", s.best_streak)));
            });
        }
        _ => {
            let frac = s.lessons_completed as f32 / total.max(1) as f32;
            let done = s.lessons_completed.to_string();
            widgets::ring(ui, frac, 68.0, &done, widgets::good());
            ui.vertical(|ui| {
                widgets::kicker(ui, "Lessons", widgets::good());
                ui.label(theme::title(
                    ui,
                    format!("{} of {total}", s.lessons_completed),
                    17.0,
                ));
                let earned = s.badges.iter().filter(|b| b.earned_on.is_some()).count();
                ui.label(small(format!("{earned} badges earned")));
            });
        }
    }
}

fn teaser(ui: &mut Ui, icon: &str, head: &str, body: &str) {
    widgets::card(ui, |ui| {
        ui.set_width(220.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon).size(26.0));
            ui.vertical(|ui| {
                ui.label(RichText::new(head).strong());
                ui.label(RichText::new(body).small().color(widgets::muted()));
            });
        });
    });
}
