use std::path::PathBuf;

use egui::{RichText, Ui};

use crate::actions::{pick_openable, youtube_url, OsAction};
use crate::app::{Screen, TrainerApp};
use crate::backend::{ContentStatus, DownloadState, Event, Lesson};
use crate::widgets;

pub fn show(app: &mut TrainerApp, ui: &mut Ui, slug: &str) {
    let Some(l) = app.course.lesson(slug).cloned() else {
        ui.label("This lesson does not exist.");
        return;
    };
    let module = app.course.module(&l.module).cloned();
    let p = app.progress.lesson(slug);

    // ----- header --------------------------------------------------------
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.link("⬅ Course map").clicked() {
            app.go(Screen::Map);
        }
        if let Some(m) = &module {
            ui.label("/");
            if ui.link(&m.title).clicked() {
                app.go(Screen::Module(m.id.clone()));
            }
        }
    });
    ui.horizontal(|ui| {
        ui.heading(RichText::new(&l.title).size(26.0).strong());
        if p.completed {
            widgets::chip(ui, "✔ completed", widgets::GOOD);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(widgets::minutes_label(l.minutes));
        ui.label("·");
        ui.label(l.difficulty.label());
        widgets::status_chip(ui, l.status);
        for t in &l.tools {
            widgets::chip(ui, t, widgets::ACCENT);
        }
    });
    ui.label(&l.summary);
    ui.horizontal(|ui| {
        if let Some(id) = &l.youtube_id {
            if ui
                .add(
                    egui::Button::new(RichText::new("▶  Watch the video").strong())
                        .fill(widgets::BAD),
                )
                .clicked()
            {
                app.os(OsAction::OpenUrl(youtube_url(id, None)));
            }
        }
        if ui.button("🌐  Official lesson page").clicked() {
            app.os(OsAction::OpenUrl(l.official_url.clone()));
        }
    });
    ui.add_space(10.0);

    before_you_start(app, ui, &l);
    ui.add_space(10.0);
    steps(app, ui, &l);
    if !l.quiz.is_empty() {
        ui.add_space(10.0);
        quiz(app, ui, &l);
    }
    ui.add_space(10.0);
    notes(app, ui, slug);
    ui.add_space(12.0);
    footer(app, ui, &l);
    ui.add_space(20.0);
}

fn before_you_start(app: &mut TrainerApp, ui: &mut Ui, l: &Lesson) {
    widgets::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("Before you start").strong().size(16.0));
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
                        ui.colored_label(widgets::BAD, error);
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
    ui.horizontal(|ui| {
        ui.label(RichText::new("Step by step").strong().size(18.0));
        if !l.steps.is_empty() {
            ui.label(
                RichText::new(format!(
                    "{} / {} done",
                    p.steps_checked.len(),
                    l.steps.len()
                ))
                .weak(),
            );
        }
        if app.course.demo_lesson.as_deref() == Some(l.slug.as_str()) {
            widgets::chip(ui, "demo steps", widgets::WARN);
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
                .color(widgets::WARN),
        );
    }

    for (i, step) in l.steps.iter().enumerate() {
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
                if let (Some(id), false) = (&l.youtube_id, step.video_at.is_empty()) {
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
                if !step.body.is_empty() {
                    ui.label(&step.body);
                }
                if !step.menu_path.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Menu").small().weak());
                        ui.label(
                            RichText::new(&step.menu_path)
                                .monospace()
                                .color(widgets::ACCENT),
                        );
                    });
                }
                if !step.expect.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("You should see").small().weak());
                        ui.label(&step.expect);
                    });
                }
                if !step.tip.is_empty() {
                    ui.label(RichText::new(format!("💡 {}", step.tip)).italics());
                }
            });
        });
    }
}

fn quiz(app: &mut TrainerApp, ui: &mut Ui, l: &Lesson) {
    let p = app.progress.lesson(&l.slug);
    ui.label(RichText::new("Check yourself").strong().size(18.0));
    ui.label(
        RichText::new(format!(
            "+{} XP per correct answer",
            crate::stub::progress::XP_QUIZ
        ))
        .weak(),
    );
    for (qi, q) in l.quiz.iter().enumerate() {
        widgets::card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(&q.q).strong());
            let answered = p.quiz.get(&qi).copied();
            let key = (l.slug.clone(), qi);
            let mut pick = app.ui.quiz_pick.get(&key).copied();
            for (ci, choice) in q.choices.iter().enumerate() {
                let mut text = RichText::new(choice);
                if answered.is_some() && ci == q.answer {
                    text = text.color(widgets::GOOD).strong();
                }
                ui.add_enabled_ui(answered.is_none(), |ui| {
                    if ui.radio(pick == Some(ci), text).clicked() {
                        pick = Some(ci);
                    }
                });
            }
            if let Some(pk) = pick {
                app.ui.quiz_pick.insert(key, pk);
            }
            match answered {
                None => {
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
                }
                Some(true) => {
                    ui.colored_label(widgets::GOOD, "✔ Correct!");
                }
                Some(false) => {
                    ui.colored_label(
                        widgets::BAD,
                        "✖ Not quite. The right answer is shown in green.",
                    );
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
                    .color(widgets::GOOD)
                    .strong(),
            );
        } else {
            let b = egui::Button::new(
                RichText::new("✔  Mark complete  (+50 XP)")
                    .strong()
                    .size(16.0),
            )
            .fill(widgets::GOOD)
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
