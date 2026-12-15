//! Desktop window and lesson player for the QUICKSURFACE trainer.
//!
//! [`run`] opens the window. It is called by the `qs-trainer` binary when no
//! subcommand is given, and by the `qs-gui` dev binary.

pub mod actions;
pub mod app;
pub mod backend;
pub mod catalog;
pub mod celebrate;
pub mod screens;
pub mod stub;
pub mod widgets;

use std::path::PathBuf;
use std::time::Duration;

pub use app::{Screen, Settings, TrainerApp};

/// Default folder for progress, notes and samples.
pub fn default_data_dir() -> PathBuf {
    directories::ProjectDirs::from("com", "qs-trainer", "qs-trainer")
        .map(|d| d.data_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("qs-trainer-data"))
}

/// Build the app: real course content, stub downloads and progress.
pub fn build_app(course: backend::Course, settings: Settings, data_dir: PathBuf) -> TrainerApp {
    let downloads =
        stub::fetch::StubDownloader::new(data_dir.join("samples"), Duration::from_secs(3));
    let progress =
        stub::progress::StubProgress::open(&course, Some(data_dir.join("progress-preview.json")));
    TrainerApp::new(
        course,
        Box::new(downloads),
        Box::new(progress),
        settings,
        data_dir,
    )
}

/// Open the trainer window and block until it closes.
///
/// Set `QS_GUI_DEMO=1` to give the first lesson placeholder demo steps.
pub fn run() -> eframe::Result {
    let demo = std::env::var_os("QS_GUI_DEMO").is_some();
    let course = catalog::load_embedded(demo).map_err(|e| {
        eframe::Error::AppCreation(format!("Could not load lesson content: {e}").into())
    })?;
    run_with(course)
}

/// Open the window for a given course (for example one loaded with
/// `qs-trainer --content DIR`).
pub fn run_with(course: backend::Course) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("QS Trainer — QUICKSURFACE course")
            .with_inner_size([1180.0, 800.0])
            .with_min_inner_size([820.0, 560.0]),
        persist_window: true,
        ..Default::default()
    };
    eframe::run_native(
        "qs-trainer",
        options,
        Box::new(|cc| {
            let settings: Settings = cc
                .storage
                .and_then(|s| eframe::get_value(s, app::SETTINGS_KEY))
                .unwrap_or_default();
            let data_dir = if settings.data_dir.trim().is_empty() {
                default_data_dir()
            } else {
                PathBuf::from(settings.data_dir.trim())
            };
            let mut app = build_app(course, settings, data_dir);
            if let Ok(start) = std::env::var("QS_GUI_START") {
                app.screen = parse_start_screen(&start);
            }
            if std::env::var_os("QS_GUI_CELEBRATE").is_some() {
                // Demo hook for screenshots: show a level-up card and confetti.
                app.celebrate.handle(&[backend::Reward::LevelUp {
                    level: 3,
                    title: stub::progress::level_title(3).into(),
                }]);
            }
            Ok(Box::new(app))
        }),
    )
}

/// `QS_GUI_START=lesson:<slug>` etc. Handy for screenshots and demos.
pub fn parse_start_screen(s: &str) -> Screen {
    match s.split_once(':') {
        Some(("lesson", slug)) => Screen::Lesson(slug.to_string()),
        Some(("module", id)) => Screen::Module(id.to_string()),
        _ => match s {
            "map" => Screen::Map,
            "stats" => Screen::Stats,
            "badges" => Screen::Badges,
            "settings" => Screen::Settings,
            _ => Screen::Home,
        },
    }
}
