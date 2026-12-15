//! Headless tests: draw every screen with a real egui context (no window)
//! and walk the "pick a lesson, get files, tick steps, finish" journey.

use std::time::Duration;

use egui::{Event as InputEvent, Key, Modifiers, RawInput};
use qs_gui::backend::Event;
use qs_gui::catalog;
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
    screens.push(Screen::Lesson(catalog::DEMO_LESSON.into()));
    screens.push(Screen::Lesson("reverse-engineering-of-turbine".into()));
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
    a.settings.theme = qs_gui::app::ThemeChoice::Dark;
    draw(&ctx, &mut a, input());
}

#[test]
fn learner_journey_pick_download_tick_finish() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    let ctx = egui::Context::default();

    // Continue goes to the first lesson of the beginner path.
    assert_eq!(a.continue_target().as_deref(), Some(catalog::DEMO_LESSON));

    // Opening a lesson with a sample starts its download.
    let slug = "reverse-engineering-of-turbine";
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

    // Tick steps and finish the demo lesson.
    a.go(Screen::Lesson(catalog::DEMO_LESSON.into()));
    a.record(Event::StepChecked {
        lesson: catalog::DEMO_LESSON.into(),
        step: 0,
    });
    assert_eq!(a.summary().xp, 10);
    assert!(
        a.celebrate.toasts.iter().any(|t| t.text == "+10 XP"),
        "ticking a step shows an XP toast"
    );
    a.complete_lesson(catalog::DEMO_LESSON);
    assert!(a.progress.lesson(catalog::DEMO_LESSON).completed);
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
    assert_ne!(a.continue_target().as_deref(), Some(catalog::DEMO_LESSON));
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

    a.go(Screen::Lesson(catalog::DEMO_LESSON.into()));
    draw(&ctx, &mut a, key(Key::ArrowRight, Modifiers::COMMAND));
    assert_eq!(a.screen, Screen::Lesson("get-started-lesson-2".into()));
    draw(&ctx, &mut a, key(Key::Enter, Modifiers::COMMAND));
    assert!(a.progress.lesson("get-started-lesson-2").completed);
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
    a.notes_mut("fit-surface")
        .push_str("remember the brush size");
    a.save_notes("fit-surface");
    let mut b = app(dir.path());
    assert_eq!(b.notes_mut("fit-surface"), "remember the brush size");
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
