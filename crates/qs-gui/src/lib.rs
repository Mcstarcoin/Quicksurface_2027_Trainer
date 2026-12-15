//! Desktop window and lesson player for the QUICKSURFACE trainer.
//!
//! [`run`] opens the window. It is called by the `qs-trainer` binary when no
//! subcommand is given, and by the `qs-gui` dev binary.

pub mod actions;
pub mod app;
pub mod backend;
pub mod catalog;
pub mod celebrate;
pub mod fetch;
pub mod progress;
pub mod screens;
pub mod sound;
pub mod stub;
pub mod theme;
pub mod update;
pub mod widgets;

use std::path::PathBuf;
use std::time::Duration;

pub use app::{Screen, Settings, TrainerApp};

/// Default folder for progress, notes and samples (shared with `qs-progress`).
pub fn default_data_dir() -> PathBuf {
    qs_progress::default_data_dir().unwrap_or_else(|| PathBuf::from("qs-trainer-data"))
}

/// Open the trainer window with the built-in lesson content and block until
/// it closes.
///
pub fn run() -> eframe::Result {
    let cat = qs_catalog::Catalog::load_embedded().map_err(|e| {
        eframe::Error::AppCreation(format!("Could not load lesson content: {e}").into())
    })?;
    run_with(cat)
}

/// Open the window for a catalog (for example one loaded with
/// `qs-trainer --content DIR`).
pub fn run_with(cat: qs_catalog::Catalog) -> eframe::Result {
    let course = catalog::from_catalog(&cat);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("QS Trainer — QUICKSURFACE course")
            .with_inner_size([1180.0, 800.0])
            .with_min_inner_size([820.0, 560.0])
            .with_icon(app_icon()),
        persist_window: true,
        ..Default::default()
    };
    eframe::run_native(
        "qs-trainer",
        options,
        Box::new(move |cc| {
            let mut settings: Settings = cc
                .storage
                .and_then(|s| eframe::get_value(s, app::SETTINGS_KEY))
                .unwrap_or_default();
            settings.migrate();
            let data_dir = if settings.data_dir.trim().is_empty() {
                default_data_dir()
            } else {
                PathBuf::from(settings.data_dir.trim())
            };
            let engine = progress::StoreEngine::open_in(&data_dir, &cat)?;
            let downloads: Box<dyn backend::Downloader> =
                if std::env::var_os("QS_GUI_FAKE_DOWNLOADS").is_some() {
                    Box::new(stub::fetch::StubDownloader::new(
                        data_dir.join("samples"),
                        Duration::from_secs(3),
                    ))
                } else {
                    Box::new(
                        fetch::FetchDownloader::new(data_dir.clone(), &cat, false)?
                            .with_repaint(cc.egui_ctx.clone()),
                    )
                };
            let mut app = TrainerApp::new(course, downloads, Box::new(engine), settings, data_dir);
            if std::env::var_os("QS_NO_SOUND").is_none() {
                app.sound.start();
            }
            if app.settings.check_updates && std::env::var_os("QS_NO_UPDATE_CHECK").is_none() {
                app.updates.start();
            }
            if let Ok(start) = std::env::var("QS_GUI_START") {
                app.screen = parse_start_screen(&start);
            }
            if std::env::var_os("QS_GUI_CELEBRATE").is_some() {
                // Demo hook for screenshots: show a level-up card and confetti.
                app.celebrate.handle(&[backend::Reward::LevelUp {
                    level: 3,
                    title: qs_progress::levels::title_for_level(3).into(),
                }]);
            }
            Ok(Box::new(app))
        }),
    )
}

/// The window and taskbar icon (the same art as the Windows .exe icon).
pub fn app_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon-256.png"))
        .unwrap_or_default()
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
