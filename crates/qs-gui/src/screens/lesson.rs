use std::path::PathBuf;

use egui::{RichText, Ui};

use crate::actions::{pick_openable, youtube_url, OsAction};
use crate::app::{LessonView, Screen, TrainerApp};
use crate::backend::{ContentStatus, DownloadState, Event, Lesson};
use crate::sound::Sfx;
use crate::theme;
use crate::widgets;

pub fn show(app: &mut TrainerApp, ui: &mut Ui, slug: &str) {
    let Some(l) = app.course.lesson(slug).cloned() else {
        ui.label("This lesson does not exist.");
        return;
    };
    let module = app.course.module(&l.module).cloned();
    let p = app.progress.lesson(slug);

    // ----- header --------------------------------------------------------
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui.link("⬅ Course map").clicked() {
            app.go(Screen::Map);
        }
        if let Some(m) = &module {
            ui.label(RichText::new("/").color(widgets::muted()));
            if ui.link(&m.title).clicked() {
                app.go(Screen::Module(m.id.clone()));
            }
        }
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(theme::title(ui, l.title.clone(), 32.0));
        if p.completed {
            ui.add_space(6.0);
            widgets::stars(ui, p.stars(l.steps.len()), 22.0);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(widgets::minutes_label(l.minutes)).color(widgets::muted()));
        ui.label(RichText::new("·").color(widgets::muted()));
        ui.label(RichText::new(l.difficulty.label()).color(widgets::muted()));
        widgets::status_chip(ui, l.status);
        for t in &l.tools {
            widgets::chip(ui, t, widgets::accent());
        }
    });
    if !l.summary.is_empty() {
        ui.label(theme::aside(ui, l.summary.clone(), 16.0));
    }
    ui.add_space(4.0);
    if l.parts.is_empty() {
        ui.horizontal(|ui| {
            if let Some(id) = &l.youtube_id {
                if ui
                    .add(widgets::primary_button(
                        "▶  Watch the video",
                        widgets::bad(),
                    ))
                    .clicked()
                {
                    app.os(OsAction::OpenUrl(youtube_url(id, None)));
                }
            }
            if ui.button("🌐  Official lesson page").clicked() {
                app.os(OsAction::OpenUrl(l.official_url.clone()));
            }
        });
    } else {
        ui.label(
            RichText::new(format!(
                "This lesson covers {} official tutorials:",
                l.parts.len()
            ))
            .color(widgets::muted()),
        );
        for (i, part) in l.parts.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("Part {}.", i + 1)).strong());
                ui.label(&part.title);
                if part.minutes > 0 {
                    ui.label(
                        RichText::new(widgets::minutes_label(part.minutes)).color(widgets::muted()),
                    );
                }
                if ui.small_button("▶ video").clicked() {
                    app.os(OsAction::OpenUrl(youtube_url(&part.youtube_id, None)));
                }
                if !part.official_url.is_empty() && ui.small_button("🌐 page").clicked() {
                    app.os(OsAction::OpenUrl(part.official_url.clone()));
                }
            });
        }
    }
    ui.add_space(12.0);

    before_you_start(app, ui, &l);
    ui.add_space(14.0);
    match app.settings.lesson_view {
        LessonView::Guided if !l.steps.is_empty() => guided(app, ui, &l),
        _ => {
            steps(app, ui, &l);
            if !l.quiz.is_empty() {
                ui.add_space(10.0);
                quiz(app, ui, &l);
            }
            ui.add_space(12.0);
            footer(app, ui, &l);
        }
    }
    ui.add_space(12.0);
    notes(app, ui, slug);
    ui.add_space(24.0);
}

/// "Guided | Checklist" switch.
fn view_switch(app: &mut TrainerApp, ui: &mut Ui) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let v = &mut app.settings.lesson_view;
        ui.selectable_value(v, LessonView::Checklist, "☰ Checklist")
            .on_hover_text("Every step as a list you tick off");
        ui.selectable_value(v, LessonView::Guided, "▶ Guided")
            .on_hover_text("One step at a time");
    });
}

// ----- guided view --------------------------------------------------------

/// What the big card in the guided view is showing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Step(usize),
    Quiz,
    Finish,
}

pub fn stages(l: &Lesson) -> Vec<Stage> {
    let mut v: Vec<Stage> = (0..l.steps.len()).map(Stage::Step).collect();
    if !l.quiz.is_empty() {
        v.push(Stage::Quiz);
    }
    v.push(Stage::Finish);
    v
}

/// Where a lesson opens: the first unticked step, else the quiz, else the end.
fn first_stage(app: &TrainerApp, l: &Lesson) -> usize {
    let p = app.progress.lesson(&l.slug);
    if let Some(i) = (0..l.steps.len()).find(|i| !p.steps_checked.contains(i)) {
        return i;
    }
    if !l.quiz.is_empty() && !p.completed && p.quiz.len() < l.quiz.len() {
        return l.steps.len();
    }
    stages(l).len() - 1
}

pub fn current_stage(app: &TrainerApp, l: &Lesson) -> usize {
    let n = stages(l).len();
    app.ui
        .stage
        .get(&l.slug)
        .copied()
        .unwrap_or_else(|| first_stage(app, l))
        .min(n - 1)
}

fn set_stage(app: &mut TrainerApp, slug: &str, i: usize) {
    app.ui.stage.insert(slug.to_string(), i);
}

/// Tick the current step (if needed) and move on. Used by the button and Enter.
pub fn advance(app: &mut TrainerApp, l: &Lesson) {
    let all = stages(l);
    let i = current_stage(app, l);
    match all[i] {
        Stage::Step(s) => {
            if !app.progress.lesson(&l.slug).steps_checked.contains(&s) {
                app.record(Event::StepChecked {
                    lesson: l.slug.clone(),
                    step: s,
                });
            } else {
                app.sound.play(Sfx::Click);
            }
            set_stage(app, &l.slug, (i + 1).min(all.len() - 1));
        }
        Stage::Quiz => {
            app.sound.play(Sfx::Click);
            set_stage(app, &l.slug, (i + 1).min(all.len() - 1));
        }
        Stage::Finish => {
            if !app.progress.lesson(&l.slug).completed {
                app.complete_lesson(&l.slug);
            } else if let Some(n) = app.course.next_lesson(&l.slug) {
                let s = n.slug.clone();
                app.go(Screen::Lesson(s));
            }
        }
    }
}

fn guided(app: &mut TrainerApp, ui: &mut Ui, l: &Lesson) {
    let all = stages(l);
    let cur = current_stage(app, l);
    let p = app.progress.lesson(&l.slug);
    let combo = app.combo.live(app.clock);

    ui.horizontal(|ui| {
        ui.label(theme::title(ui, "Step by step", 22.0));
        ui.label(
            RichText::new(format!(
                "{} / {} ticked",
                p.steps_checked.len(),
                l.steps.len()
            ))
            .color(widgets::muted()),
        );
        if combo >= 2 {
            widgets::chip(ui, &format!("🔥 combo ×{combo}"), widgets::flame())
                .on_hover_text("Tick steps one after another to keep the combo going");
        }
        view_switch(app, ui);
    });
    if l.status == ContentStatus::Draft {
        ui.label(
            RichText::new("Draft: these steps have not been checked in QUICKSURFACE 2027 yet.")
                .small()
                .color(widgets::warn()),
        );
    }
    ui.add_space(6.0);

    if let Some(i) = step_track(ui, &all, cur, &p, l.quiz.len()) {
        app.sound.play(Sfx::Click);
        set_stage(app, &l.slug, i);
    }
    ui.add_space(10.0);

    // Ease the card in when the stage changes.
    let id = egui::Id::unique(("stage-anim", &l.slug));
    let shown = ui.ctx().animate_value_with_time(id, cur as f32, 0.22);
    let k = (cur as f32 - shown).abs().min(1.0);
    ui.add_space(k * 18.0);
    let opacity = 1.0 - k * 0.85;

    let typing = ui.ctx().egui_wants_keyboard_input();
    let modal = !app.celebrate.cards.is_empty();
    match all[cur] {
        Stage::Step(s) => {
            let step = l.steps[s].clone();
            let done = p.steps_checked.contains(&s);
            let col = if done {
                widgets::good()
            } else {
                widgets::accent()
            };
            widgets::accent_card(ui, col, |ui| {
                ui.set_opacity(opacity);
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    widgets::kicker(ui, &format!("Step {} of {}", s + 1, l.steps.len()), col);
                    if let Some(part) = step.part.and_then(|p| l.parts.get(p)) {
                        widgets::chip(ui, &part.title, widgets::muted());
                    }
                    if done {
                        widgets::chip(ui, "✔ done", widgets::good());
                    }
                    if let (Some(id), false) = (&step.youtube_id, step.video_at.is_empty()) {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button(format!("▶ video at {}", step.video_at))
                                .on_hover_text("Open the video at this point")
                                .clicked()
                            {
                                app.os(OsAction::OpenUrl(youtube_url(id, Some(&step.video_at))));
                            }
                        });
                    }
                });
                ui.label(theme::title(ui, step.title.clone(), 24.0));
                ui.add_space(4.0);
                step_details(ui, &step, 15.5);
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let label = if done {
                        "Next  ▶"
                    } else if s + 1 == l.steps.len() {
                        "✔  Done!"
                    } else {
                        "✔  Done, next step"
                    };
                    let b = widgets::primary_button(label, col);
                    if ui.add(b).on_hover_text("Enter").clicked() {
                        advance(app, l);
                    }
                    if s > 0 && ui.button("◀  Back").clicked() {
                        set_stage(app, &l.slug, cur - 1);
                    }
                    if done && ui.link("Untick").clicked() {
                        app.record(Event::StepUnchecked {
                            lesson: l.slug.clone(),
                            step: s,
                        });
                    }
                    ui.label(
                        RichText::new(format!("+{} XP", qs_progress::event::XP_STEP))
                            .color(widgets::gold()),
                    );
                });
            });
        }
        Stage::Quiz => {
            widgets::accent_card(ui, widgets::gold(), |ui| {
                ui.set_opacity(opacity);
                ui.set_width(ui.available_width());
                widgets::kicker(ui, "Checkpoint", widgets::gold());
                ui.label(theme::title(ui, "Check yourself", 24.0));
                ui.label(
                    theme::aside(
                        ui,
                        format!(
                            "+{} XP per right answer. Get them all on the first try for a flawless ★★★ finish.",
                            qs_progress::event::XP_QUIZ
                        ),
                        15.0,
                    ),
                );
                ui.add_space(6.0);
                quiz_questions(app, ui, l);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(widgets::primary_button("Continue  ▶", widgets::gold()))
                        .on_hover_text("Enter")
                        .clicked()
                    {
                        advance(app, l);
                    }
                    if cur > 0 && ui.button("◀  Back").clicked() {
                        set_stage(app, &l.slug, cur - 1);
                    }
                });
            });
        }
        Stage::Finish => finish_card(app, ui, l, opacity),
    }

    if !typing && !modal && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
    {
        advance(app, l);
    }

    ui.add_space(10.0);
    small_nav(app, ui, l);
}

fn step_details(ui: &mut Ui, step: &crate::backend::Step, size: f32) {
    if !step.body.is_empty() {
        ui.label(RichText::new(&step.body).size(size));
    }
    if !step.menu_path.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Menu").small().color(widgets::muted()));
            ui.label(
                RichText::new(&step.menu_path)
                    .monospace()
                    .color(widgets::accent()),
            );
        });
    }
    if !step.expect.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("You should see")
                    .small()
                    .color(widgets::muted()),
            );
            ui.label(RichText::new(&step.expect).color(widgets::good()));
        });
    }
    if !step.tip.is_empty() {
        ui.label(
            RichText::new(format!("💡 {}", step.tip))
                .italics()
                .color(widgets::gold()),
        );
    }
}

/// The dots across the top of the guided view. Returns a clicked stage.
fn step_track(
    ui: &mut Ui,
    all: &[Stage],
    cur: usize,
    p: &crate::backend::LessonProgress,
    questions: usize,
) -> Option<usize> {
    let n = all.len();
    let width = ui.available_width().min(820.0);
    let h = 34.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, h), egui::Sense::hover());
    let gap = if n > 1 {
        (width - 30.0) / (n - 1) as f32
    } else {
        0.0
    };
    let center = |i: usize| egui::pos2(rect.left() + 15.0 + gap * i as f32, rect.center().y);
    let done_of = |s: &Stage| match s {
        Stage::Step(i) => p.steps_checked.contains(i),
        Stage::Quiz => questions > 0 && p.quiz.len() >= questions,
        Stage::Finish => p.completed,
    };
    let painter = ui.painter_at(rect.expand(4.0));
    for i in 1..n {
        let col = if done_of(&all[i - 1]) {
            widgets::good()
        } else {
            theme::card_edge()
        };
        painter.line_segment([center(i - 1), center(i)], egui::Stroke::new(2.5, col));
    }
    let mut clicked = None;
    for (i, s) in all.iter().enumerate() {
        let c = center(i);
        let r = if i == cur { 11.0 } else { 8.0 };
        let hit = egui::Rect::from_center_size(c, egui::vec2(26.0, 30.0));
        let resp = ui
            .interact(hit, ui.scope_id().with(("track", i)), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(match s {
                Stage::Step(k) => format!("Step {}", k + 1),
                Stage::Quiz => "Checkpoint quiz".into(),
                Stage::Finish => "Finish line".into(),
            });
        if resp.clicked() {
            clicked = Some(i);
        }
        let done = done_of(s);
        let base = match s {
            Stage::Quiz => widgets::gold(),
            Stage::Finish => widgets::good(),
            Stage::Step(_) => widgets::accent(),
        };
        let fill = if done {
            widgets::good()
        } else {
            ui.visuals().panel_fill
        };
        painter.circle(
            c,
            r,
            fill,
            egui::Stroke::new(2.0, if done { widgets::good() } else { base }),
        );
        if i == cur {
            painter.circle_stroke(c, r + 4.0, egui::Stroke::new(1.5, base.gamma_multiply(0.6)));
        }
        let glyph = match s {
            Stage::Finish => "⚑",
            Stage::Quiz => "?",
            Stage::Step(_) if done => "✔",
            _ => "",
        };
        if !glyph.is_empty() {
            let col = if done { theme::on_fill() } else { base };
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                glyph,
                egui::FontId::proportional(r * 1.1),
                col,
            );
        }
    }
    clicked
}

fn finish_card(app: &mut TrainerApp, ui: &mut Ui, l: &Lesson, opacity: f32) {
    let p = app.progress.lesson(&l.slug);
    let flawless_now = p.is_flawless(l.steps.len(), l.quiz.len());
    let next = app
        .course
        .next_lesson(&l.slug)
        .map(|x| (x.slug.clone(), x.title.clone()));
    widgets::accent_card(ui, widgets::good(), |ui| {
        ui.set_opacity(opacity);
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            if p.completed {
                widgets::kicker(ui, "Lesson complete", widgets::good());
                widgets::stars(ui, p.stars(l.steps.len()), 44.0);
                ui.label(theme::title(ui, finish_line(p.stars(l.steps.len())), 26.0));
                let right = p.quiz.values().filter(|c| **c).count();
                let mut bits = vec![format!(
                    "{} of {} steps",
                    p.steps_checked.len(),
                    l.steps.len()
                )];
                if !l.quiz.is_empty() {
                    bits.push(format!("{right} of {} quiz answers right", l.quiz.len()));
                }
                ui.label(theme::aside(ui, bits.join("  ·  "), 15.0));
                ui.add_space(10.0);
                match &next {
                    Some((slug, title)) => {
                        if ui
                            .add(widgets::primary_button("Next lesson  ▶", widgets::accent()))
                            .on_hover_text("Enter")
                            .clicked()
                        {
                            app.go(Screen::Lesson(slug.clone()));
                        }
                        ui.label(RichText::new(title).color(widgets::muted()));
                    }
                    None => {
                        ui.label(theme::title(ui, "🎉 That was the last lesson!", 20.0));
                    }
                }
            } else {
                widgets::kicker(ui, "Finish line", widgets::good());
                ui.label(theme::title(ui, "Ready to wrap this one up?", 26.0));
                let missing = l.steps.len().saturating_sub(p.steps_checked.len());
                let hint = if flawless_now {
                    "Every step ticked and every answer right first time: this is a flawless ★★★ finish!".to_string()
                } else if missing > 0 {
                    format!("{missing} step(s) not ticked yet. You can still finish, or go back for more stars.")
                } else {
                    "All steps ticked: ★★ finish.".to_string()
                };
                ui.label(theme::aside(ui, hint, 15.0));
                ui.add_space(10.0);
                let mut text = format!("✔  Finish lesson  +{} XP", qs_progress::event::XP_LESSON);
                if flawless_now {
                    text.push_str(&format!(" +{}", qs_progress::event::XP_PERFECT));
                }
                if ui
                    .add(widgets::primary_button(&text, widgets::good()))
                    .on_hover_text("Enter or Ctrl+Enter")
                    .clicked()
                {
                    app.complete_lesson(&l.slug);
                }
            }
        });
    });
}

fn finish_line(stars: u8) -> &'static str {
    match stars {
        3 => "Flawless!",
        2 => "Nicely done!",
        _ => "Lesson finished",
    }
}

/// Previous / next lesson links under the guided card.
fn small_nav(app: &mut TrainerApp, ui: &mut Ui, l: &Lesson) {
    let prev = app
        .course
        .prev_lesson(&l.slug)
        .map(|x| (x.slug.clone(), x.title.clone()));
    let next = app
        .course
        .next_lesson(&l.slug)
        .map(|x| (x.slug.clone(), x.title.clone()));
    ui.horizontal(|ui| {
        if let Some((slug, title)) = &prev {
            if ui.link(format!("◀ {title}")).clicked() {
                app.go(Screen::Lesson(slug.clone()));
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some((slug, title)) = &next {
                if ui.link(format!("{title} ▶")).clicked() {
                    app.go(Screen::Lesson(slug.clone()));
                }
            }
        });
    });
}

fn before_you_start(app: &mut TrainerApp, ui: &mut Ui, l: &Lesson) {
    widgets::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(crate::theme::title(ui, "Before you start", 20.0));
        let note = if l.version_note.is_empty() {
            "Videos were recorded in earlier QUICKSURFACE releases. If a menu has moved in \
             2027, look for the same tool name."
        } else {
            l.version_note.as_str()
        };
        ui.label(RichText::new(note).weak().small());
        ui.add_space(4.0);

        if !l.builtin_example.is_empty() {
            ui.horizontal(|ui| {
                ui.label("This lesson uses an example that ships with QUICKSURFACE:");
                ui.label(RichText::new(&l.builtin_example).monospace().strong());
            });
        }
        if l.samples.is_empty() && l.builtin_example.is_empty() {
            ui.label(
                "No sample file for this lesson: use your own scan or follow along with the video.",
            );
        }

        for sample in &l.samples {
            let state = app.downloads.state(sample);
            let folder = app.downloads.folder(sample);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("📦 {sample}")).strong());
                widgets::download_chip(ui, &state);
            });
            match &state {
                DownloadState::NotStarted | DownloadState::Failed { .. } => {
                    if let DownloadState::Failed { error } = &state {
                        ui.colored_label(widgets::bad(), error);
                    }
                    if ui.button("⬇  Download sample files").clicked() {
                        app.downloads.ensure(sample);
                    }
                }
                DownloadState::Queued => {
                    ui.label(RichText::new("Waiting for other downloads…").weak());
                }
                DownloadState::Downloading { fraction } => {
                    ui.add(
                        egui::ProgressBar::new(*fraction)
                            .desired_width(280.0)
                            .animate(true),
                    );
                }
                DownloadState::Ready { folder } => {
                    ui.label(
                        RichText::new(format!("Saved in {}", folder.display()))
                            .small()
                            .weak(),
                    );
                    open_buttons(app, ui, folder.clone());
                }
            }
            if !state.is_ready() {
                ui.label(
                    RichText::new(format!("Will be saved in {}", folder.display()))
                        .small()
                        .weak(),
                );
            }
        }
    });
}

fn open_buttons(app: &mut TrainerApp, ui: &mut Ui, folder: PathBuf) {
    ui.horizontal(|ui| {
        if ui.button("📂  Open folder").clicked() {
            app.os(OsAction::OpenFolder(folder.clone()));
        }
        let exe = app.settings.quicksurface_exe.trim().to_string();
        let btn = ui.add_enabled(
            !exe.is_empty(),
            egui::Button::new("🚀  Open in QUICKSURFACE"),
        );
        let btn = if exe.is_empty() {
            btn.on_disabled_hover_text("Set the QUICKSURFACE program in Settings first.")
        } else {
            btn
        };
        if btn.clicked() {
            app.os(OsAction::LaunchQuickSurface {
                exe: PathBuf::from(exe),
                file: pick_openable(&folder),
            });
        }
    });
}

fn steps(app: &mut TrainerApp, ui: &mut Ui, l: &Lesson) {
    let p = app.progress.lesson(&l.slug);
    let combo = app.combo.live(app.clock);
    ui.horizontal(|ui| {
        ui.label(theme::title(ui, "Step by step", 22.0));
        if !l.steps.is_empty() {
            ui.label(
                RichText::new(format!(
                    "{} / {} done",
                    p.steps_checked.len(),
                    l.steps.len()
                ))
                .color(widgets::muted()),
            );
            if combo >= 2 {
                widgets::chip(ui, &format!("🔥 combo ×{combo}"), widgets::flame());
            }
            view_switch(app, ui);
        }
    });

    if l.steps.is_empty() {
        widgets::card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label("✏ Written steps for this lesson are on the way.");
            ui.label(
                RichText::new(
                    "For now: watch the video, work along in QUICKSURFACE, then press Mark complete.",
                )
                .weak(),
            );
        });
        return;
    }
    if l.status == ContentStatus::Draft {
        ui.label(
            RichText::new("Draft: these steps have not been checked in QUICKSURFACE 2027 yet.")
                .small()
                .color(widgets::warn()),
        );
    }

    let mut last_part = None;
    for (i, step) in l.steps.iter().enumerate() {
        if step.part.is_some() && step.part != last_part {
            last_part = step.part;
            if let Some(part) = step.part.and_then(|p| l.parts.get(p)) {
                ui.add_space(6.0);
                ui.label(theme::title(
                    ui,
                    format!("Part {}: {}", step.part.unwrap_or(0) + 1, part.title),
                    18.0,
                ));
            }
        }
        let checked = p.steps_checked.contains(&i);
        widgets::card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let mut c = checked;
                if ui
                    .checkbox(
                        &mut c,
                        RichText::new(format!("{}. {}", i + 1, step.title))
                            .strong()
                            .size(15.0),
                    )
                    .changed()
                {
                    let ev = if c {
                        Event::StepChecked {
                            lesson: l.slug.clone(),
                            step: i,
                        }
                    } else {
                        Event::StepUnchecked {
                            lesson: l.slug.clone(),
                            step: i,
                        }
                    };
                    app.record(ev);
                }
                if let (Some(id), false) = (&step.youtube_id, step.video_at.is_empty()) {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button(format!("▶ {}", step.video_at))
                            .on_hover_text("Open the video at this point")
                            .clicked()
                        {
                            app.os(OsAction::OpenUrl(youtube_url(id, Some(&step.video_at))));
                        }
                    });
                }
            });
            ui.indent(("step", i), |ui| {
                step_details(ui, step, 14.5);
            });
        });
    }
}

fn quiz(app: &mut TrainerApp, ui: &mut Ui, l: &Lesson) {
    ui.label(theme::title(ui, "Check yourself", 22.0));
    ui.label(
        RichText::new(format!(
            "+{} XP per correct answer",
            qs_progress::event::XP_QUIZ
        ))
        .color(widgets::muted()),
    );
    quiz_questions(app, ui, l);
}

fn quiz_questions(app: &mut TrainerApp, ui: &mut Ui, l: &Lesson) {
    let p = app.progress.lesson(&l.slug);
    for (qi, q) in l.quiz.iter().enumerate() {
        widgets::card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(&q.q).strong().size(15.5));
            let key = (l.slug.clone(), qi);
            let answered = p.quiz.get(&qi).copied();
            // A wrong answer can be retried; picking again clears the result.
            let locked = answered == Some(true);
            let mut pick = app.ui.quiz_pick.get(&key).copied();
            for (ci, choice) in q.choices.iter().enumerate() {
                let mut text = RichText::new(choice);
                if locked && ci == q.answer {
                    text = text.color(widgets::good()).strong();
                }
                ui.add_enabled_ui(!locked, |ui| {
                    if ui.radio(pick == Some(ci), text).clicked() {
                        pick = Some(ci);
                    }
                });
            }
            if let Some(pk) = pick {
                app.ui.quiz_pick.insert(key, pk);
            }
            let tries = p.quiz_attempts.get(&qi).copied().unwrap_or(0);
            match answered {
                Some(true) => {
                    let msg = if tries <= 1 {
                        "✔ Correct, first try!"
                    } else {
                        "✔ Correct!"
                    };
                    ui.colored_label(widgets::good(), msg);
                }
                _ => {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(pick.is_some(), egui::Button::new("Check answer"))
                            .clicked()
                        {
                            app.record(Event::QuizAnswered {
                                lesson: l.slug.clone(),
                                question: qi,
                                correct: pick == Some(q.answer),
                            });
                        }
                        if answered == Some(false) {
                            ui.colored_label(
                                widgets::bad(),
                                "✖ Not quite. Pick another answer and try again.",
                            );
                        }
                    });
                }
            }
        });
    }
}

fn notes(app: &mut TrainerApp, ui: &mut Ui, slug: &str) {
    egui::CollapsingHeader::new(RichText::new("📝 My notes").strong())
        .default_open(false)
        .show(ui, |ui| {
            let text = app.notes_mut(slug);
            let resp = ui.add(
                egui::TextEdit::multiline(text)
                    .hint_text("Anything you want to remember about this lesson…")
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            );
            if resp.lost_focus() {
                app.save_notes(slug);
            }
            ui.label(
                RichText::new("Saved on this computer when you click away.")
                    .small()
                    .weak(),
            );
        });
}

fn footer(app: &mut TrainerApp, ui: &mut Ui, l: &Lesson) {
    let prev = app
        .course
        .prev_lesson(&l.slug)
        .map(|x| (x.slug.clone(), x.title.clone()));
    let next = app
        .course
        .next_lesson(&l.slug)
        .map(|x| (x.slug.clone(), x.title.clone()));
    let completed = app.progress.lesson(&l.slug).completed;
    ui.separator();
    ui.horizontal(|ui| {
        if let Some((slug, title)) = &prev {
            if ui.button("◀  Previous").on_hover_text(title).clicked() {
                app.go(Screen::Lesson(slug.clone()));
            }
        }
        ui.add_space(12.0);
        if completed {
            ui.label(
                RichText::new("✔ Lesson complete")
                    .color(widgets::good())
                    .strong(),
            );
        } else {
            let b = egui::Button::new(
                RichText::new("✔  Mark complete  (+50 XP)")
                    .strong()
                    .size(16.0),
            )
            .fill(widgets::good())
            .min_size(egui::vec2(200.0, 34.0));
            if ui.add(b).on_hover_text("Ctrl+Enter").clicked() {
                app.complete_lesson(&l.slug);
            }
        }
        ui.add_space(12.0);
        if let Some((slug, title)) = &next {
            if ui.button("Next  ▶").on_hover_text(title).clicked() {
                app.go(Screen::Lesson(slug.clone()));
            }
        }
    });
}
