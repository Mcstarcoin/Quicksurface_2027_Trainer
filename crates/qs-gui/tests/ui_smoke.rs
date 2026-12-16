//! Headless tests: draw every screen with a real egui context (no window)
//! and walk the "pick a lesson, get files, tick steps, finish" journey.

use std::time::Duration;

use egui::{Event as InputEvent, Key, Modifiers, RawInput};
use qs_gui::backend::Event;
use qs_gui::catalog;

const FIRST: &str = "get-started-part-1";
use qs_gui::progress::StoreEngine;
use qs_gui::stub::fetch::StubDownloader;
use qs_gui::{Screen, Settings, TrainerApp};

fn app(dir: &std::path::Path) -> TrainerApp {
    let course = catalog::load_course();
    let dl = StubDownloader::new(dir.join("samples"), Duration::from_millis(1));
    let progress = StoreEngine::in_memory(&qs_catalog::Catalog::load_embedded().unwrap());
    let mut a = TrainerApp::new(
        course,
        Box::new(dl),
        Box::new(progress),
        Settings::default(),
        dir.to_path_buf(),
    );
    a.dry_run = true;
    a
}

fn input() -> RawInput {
    RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1200.0, 800.0),
        )),
        ..Default::default()
    }
}

fn draw(ctx: &egui::Context, app: &mut TrainerApp, raw: RawInput) {
    let mut out = ctx.run_ui(raw, |ui| app.frame(ui));
    out.textures_delta.clear();
}

fn key(k: Key, modifiers: Modifiers) -> RawInput {
    let mut raw = input();
    raw.events.push(InputEvent::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    raw
}

#[test]
fn every_screen_draws() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    let ctx = egui::Context::default();
    let course = catalog::load_course();
    let mut screens = vec![
        Screen::Home,
        Screen::Map,
        Screen::Stats,
        Screen::Badges,
        Screen::Settings,
    ];
    screens.extend(course.modules.iter().map(|m| Screen::Module(m.id.clone())));
    // A lesson with a built-in example, one with samples, one with neither.
    screens.push(Screen::Lesson(FIRST.into()));
    screens.push(Screen::Lesson("project-turbines-and-impellers".into()));
    screens.push(Screen::Lesson("reverse-engineering-threads".into()));
    for s in screens {
        a.go(s);
        for _ in 0..3 {
            draw(&ctx, &mut a, input());
        }
    }
    // Search results and the dark theme also draw.
    a.go(Screen::Map);
    a.ui.search = "align".into();
    draw(&ctx, &mut a, input());
    a.settings.theme = qs_gui::app::ThemeChoice::Light;
    draw(&ctx, &mut a, input());
    // The checklist view of a lesson, in a bigger text size.
    a.settings.lesson_view = qs_gui::app::LessonView::Checklist;
    a.settings.ui_scale = 1.75;
    a.go(Screen::Lesson("get-started-part-2".into()));
    for _ in 0..3 {
        draw(&ctx, &mut a, input());
    }
}

#[test]
fn learner_journey_pick_download_tick_finish() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    let ctx = egui::Context::default();

    // Continue goes to the first lesson of the beginner path.
    assert_eq!(a.continue_target().as_deref(), Some(FIRST));

    // Opening a lesson with a sample starts its download.
    let slug = "project-turbines-and-impellers";
    a.go(Screen::Lesson(slug.into()));
    assert!(a.lesson_download_state(slug).is_some());
    for _ in 0..200 {
        draw(&ctx, &mut a, input());
        if a.lesson_download_state(slug).unwrap().is_ready() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(a.lesson_download_state(slug).unwrap().is_ready());

    // Tick a step and finish the first lesson.
    a.go(Screen::Lesson(FIRST.into()));
    a.record(Event::StepChecked {
        lesson: FIRST.into(),
        step: 0,
    });
    assert_eq!(a.summary().xp, 10);
    assert!(
        a.celebrate.toasts.iter().any(|t| t.text == "+10 XP"),
        "ticking a step shows an XP toast"
    );
    a.complete_lesson(FIRST);
    assert!(a.progress.lesson(FIRST).completed);
    assert_eq!(a.summary().xp, 60);
    assert!(
        a.celebrate
            .cards
            .iter()
            .any(|c| c.title.contains("First Import")),
        "finishing a lesson shows a badge card"
    );
    assert!(a
        .summary()
        .badges
        .iter()
        .any(|b| b.info.id == "first-import" && b.earned_on.is_some()));
    draw(&ctx, &mut a, input());

    // Continue now points past the finished lesson.
    assert_ne!(a.continue_target().as_deref(), Some(FIRST));
}

#[test]
fn keyboard_navigation() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    let ctx = egui::Context::default();
    draw(&ctx, &mut a, input());

    draw(&ctx, &mut a, key(Key::Num2, Modifiers::COMMAND));
    assert_eq!(a.screen, Screen::Map);
    draw(&ctx, &mut a, key(Key::Num3, Modifiers::COMMAND));
    assert_eq!(a.screen, Screen::Stats);
    draw(&ctx, &mut a, key(Key::ArrowLeft, Modifiers::ALT));
    assert_eq!(a.screen, Screen::Map);

    a.go(Screen::Lesson(FIRST.into()));
    draw(&ctx, &mut a, key(Key::ArrowRight, Modifiers::COMMAND));
    assert_eq!(a.screen, Screen::Lesson("get-started-part-2".into()));
    draw(&ctx, &mut a, key(Key::Enter, Modifiers::COMMAND));
    assert!(a.progress.lesson("get-started-part-2").completed);
}

#[test]
fn video_and_folder_buttons_queue_os_actions() {
    use qs_gui::actions::{youtube_url, OsAction};
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    a.os(OsAction::OpenUrl(youtube_url("abc", Some("01:42"))));
    let ctx = egui::Context::default();
    draw(&ctx, &mut a, input());
    assert_eq!(
        a.os_actions,
        vec![OsAction::OpenUrl(
            "https://www.youtube.com/watch?v=abc&t=102s".into()
        )]
    );
}

#[test]
fn notes_persist_to_disk() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    a.notes_mut("primitives")
        .push_str("remember the brush size");
    a.save_notes("primitives");
    let mut b = app(dir.path());
    assert_eq!(b.notes_mut("primitives"), "remember the brush size");
}

#[test]
fn rewards_reach_the_celebration_queue() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    for l in catalog::load_course().lessons_in("alignment") {
        a.complete_lesson(&l.slug);
    }
    let titles: Vec<String> = a.celebrate.cards.iter().map(|c| c.title.clone()).collect();
    assert!(
        titles.iter().any(|t| t.contains("Alignment Ace")),
        "{titles:?}"
    );
    assert!(titles.iter().any(|t| t.starts_with("Level")), "{titles:?}");
}

#[test]
fn guided_lesson_walks_steps_quiz_and_finish_with_enter() {
    use qs_gui::sound::Sfx;
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    let ctx = egui::Context::default();
    let slug = "get-started-part-2";
    let lesson = catalog::load_course().lesson(slug).unwrap().clone();
    assert!(!lesson.steps.is_empty() && !lesson.quiz.is_empty());
    a.go(Screen::Lesson(slug.into()));
    draw(&ctx, &mut a, input());

    // Enter ticks the step on show and moves on, building a combo.
    // Longer lessons can level you up halfway: Enter closes those cards first.
    for _ in 0..lesson.steps.len() {
        let mut guard = 0;
        while !a.celebrate.cards.is_empty() && guard < 20 {
            draw(&ctx, &mut a, key(Key::Enter, Modifiers::NONE));
            guard += 1;
        }
        draw(&ctx, &mut a, key(Key::Enter, Modifiers::NONE));
    }
    let p = a.progress.lesson(slug);
    assert_eq!(p.steps_checked.len(), lesson.steps.len());
    assert_eq!(a.combo.count as usize, lesson.steps.len());
    let combos: Vec<u32> = a
        .sound
        .history
        .iter()
        .filter_map(|s| match s {
            Sfx::Step { combo } => Some(*combo),
            _ => None,
        })
        .collect();
    assert_eq!(combos.first(), Some(&1));
    // A level-up on the way plays its own sound instead of that step's.
    assert!(combos.windows(2).all(|w| w[1] > w[0]), "{combos:?}");

    // Now on the quiz checkpoint: answer everything right first time.
    for (qi, q) in lesson.quiz.iter().enumerate() {
        a.record(Event::QuizAnswered {
            lesson: slug.into(),
            question: qi,
            correct: true,
        });
        let _ = q;
    }
    assert_eq!(a.sound.history.last(), Some(&Sfx::Correct));
    // Enter first closes any level-up or badge cards, then moves on.
    let mut guard = 0;
    while !a.celebrate.cards.is_empty() && guard < 20 {
        draw(&ctx, &mut a, key(Key::Enter, Modifiers::NONE));
        guard += 1;
    }
    draw(&ctx, &mut a, key(Key::Enter, Modifiers::NONE)); // to the finish line
    let xp_before = a.summary().xp;
    draw(&ctx, &mut a, key(Key::Enter, Modifiers::NONE)); // finish
    let p = a.progress.lesson(slug);
    assert!(p.completed);
    assert!(
        p.perfect,
        "every step and answer right first time is flawless"
    );
    assert_eq!(p.stars(lesson.steps.len()), 3);
    assert!(a.summary().xp >= xp_before + 50 + 25);
    assert!(a
        .celebrate
        .toasts
        .iter()
        .any(|t| t.text.contains("Flawless")));
    // Steps + quiz pass the daily goal too.
    assert!(a
        .celebrate
        .toasts
        .iter()
        .any(|t| t.text.contains("Daily goal")));
    for _ in 0..3 {
        draw(&ctx, &mut a, input());
    }
}

#[test]
fn wrong_quiz_answer_can_be_retried_but_is_not_flawless() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    let slug = "get-started-part-2";
    let lesson = catalog::load_course().lesson(slug).unwrap().clone();
    for i in 0..lesson.steps.len() {
        a.record(Event::StepChecked {
            lesson: slug.into(),
            step: i,
        });
    }
    for qi in 0..lesson.quiz.len() {
        a.record(Event::QuizAnswered {
            lesson: slug.into(),
            question: qi,
            correct: qi != 0,
        });
    }
    a.record(Event::QuizAnswered {
        lesson: slug.into(),
        question: 0,
        correct: true,
    });
    a.complete_lesson(slug);
    let p = a.progress.lesson(slug);
    assert!(p.completed && !p.perfect);
    assert_eq!(p.stars(lesson.steps.len()), 2);
}

#[test]
fn text_size_follows_settings_keys_and_is_clamped() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    let ctx = egui::Context::default();
    a.settings.ui_scale = 1.5;
    draw(&ctx, &mut a, input());
    draw(&ctx, &mut a, input());
    assert!((ctx.zoom_factor() - 1.5).abs() < 1e-3);

    // egui's own Ctrl + shortcut is picked up and saved.
    draw(&ctx, &mut a, key(Key::Plus, Modifiers::COMMAND));
    draw(&ctx, &mut a, input());
    assert!(a.settings.ui_scale > 1.5, "{}", a.settings.ui_scale);

    a.zoom_by(100);
    draw(&ctx, &mut a, input());
    assert_eq!(a.settings.ui_scale, qs_gui::app::MAX_ZOOM);
    a.zoom_by(-100);
    draw(&ctx, &mut a, input());
    assert_eq!(a.settings.ui_scale, qs_gui::app::MIN_ZOOM);
}

#[test]
fn old_settings_move_to_the_new_look_once() {
    let old: Settings =
        serde_json::from_str(r#"{"theme":"System","celebrations":true,"ui_scale":0}"#).unwrap();
    let mut s = old.clone();
    s.migrate();
    assert_eq!(s.theme, qs_gui::app::ThemeChoice::Dark);
    assert_eq!(s.ui_scale, 1.0);
    assert!(s.sound);
    // After that the learner's own choice sticks.
    s.theme = qs_gui::app::ThemeChoice::Light;
    s.migrate();
    assert_eq!(s.theme, qs_gui::app::ThemeChoice::Light);
}
