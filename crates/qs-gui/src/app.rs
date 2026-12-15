//! App state, navigation and the frame loop.

use std::collections::HashMap;
use std::path::PathBuf;

use egui::{Key, KeyboardShortcut, Modifiers, RichText, Ui};
use serde::{Deserialize, Serialize};

use crate::actions::OsAction;
use crate::backend::{Course, DownloadState, Downloader, Event, ProgressEngine, Summary};
use crate::celebrate::Celebrations;
use crate::screens;
use crate::widgets;

pub const SETTINGS_KEY: &str = "qs-gui-settings";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    /// Empty means the OS default data folder.
    pub data_dir: String,
    pub quicksurface_exe: String,
    pub auto_download: bool,
    pub celebrations: bool,
    /// Look for a newer release on GitHub when the window opens.
    pub check_updates: bool,
    pub path: String,
    pub last_lesson: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            data_dir: String::new(),
            quicksurface_exe: String::new(),
            auto_download: true,
            celebrations: true,
            check_updates: true,
            path: "beginner".into(),
            last_lesson: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Map,
    Module(String),
    Lesson(String),
    Stats,
    Badges,
    Settings,
}

impl Screen {
    pub fn nav_label(&self) -> &'static str {
        match self {
            Screen::Home => "Home",
            Screen::Map | Screen::Module(_) | Screen::Lesson(_) => "Course",
            Screen::Stats => "Stats",
            Screen::Badges => "Badges",
            Screen::Settings => "Settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StatusFilter {
    #[default]
    All,
    NotStarted,
    InProgress,
    Done,
}

#[derive(Default)]
pub struct UiState {
    pub search: String,
    pub filter: StatusFilter,
    pub notes: HashMap<String, String>,
    pub quiz_pick: HashMap<(String, usize), usize>,
    pub transfer_text: String,
    pub flash: Option<(String, bool)>,
    pub focus_search: bool,
}

/// What the window holds.
pub struct TrainerApp {
    pub course: Course,
    pub downloads: Box<dyn Downloader>,
    pub progress: Box<dyn ProgressEngine>,
    pub settings: Settings,
    pub screen: Screen,
    history: Vec<Screen>,
    pub ui: UiState,
    pub celebrate: Celebrations,
    /// OS actions from this frame. Run at the end of the frame unless
    /// `dry_run` is set (tests).
    pub os_actions: Vec<OsAction>,
    pub dry_run: bool,
    pub data_dir: PathBuf,
    /// Background "newer version?" check. Idle until started.
    pub updates: crate::update::UpdateCheck,
    session_secs: f32,
    theme_applied: Option<ThemeChoice>,
    summary: Summary,
}

pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+1 … Ctrl+5", "Home, Course, Stats, Badges, Settings"),
    ("Alt+Left or Esc", "Back"),
    ("Ctrl+F", "Search lessons"),
    ("Ctrl+Right / Ctrl+Left", "Next / previous lesson"),
    ("Ctrl+Enter", "Mark lesson complete"),
    ("Tab / Shift+Tab, Space", "Move between and press buttons"),
];

impl TrainerApp {
    pub fn new(
        course: Course,
        downloads: Box<dyn Downloader>,
        progress: Box<dyn ProgressEngine>,
        settings: Settings,
        data_dir: PathBuf,
    ) -> Self {
        let summary = progress.summary();
        let mut celebrate = Celebrations::default();
        celebrate.enabled = settings.celebrations;
        Self {
            course,
            downloads,
            progress,
            settings,
            screen: Screen::Home,
            history: Vec::new(),
            ui: UiState::default(),
            celebrate,
            os_actions: Vec::new(),
            dry_run: false,
            data_dir,
            updates: Default::default(),
            session_secs: 0.0,
            theme_applied: None,
            summary,
        }
    }

    pub fn summary(&self) -> &Summary {
        &self.summary
    }

    // ----- navigation -----------------------------------------------------

    pub fn go(&mut self, screen: Screen) {
        if screen == self.screen {
            return;
        }
        if let Screen::Lesson(slug) = &screen {
            self.on_open_lesson(slug.clone());
        }
        let prev = std::mem::replace(&mut self.screen, screen);
        self.history.push(prev);
        if self.history.len() > 50 {
            self.history.remove(0);
        }
    }

    pub fn back(&mut self) {
        if let Some(prev) = self.history.pop() {
            self.screen = prev;
        } else {
            self.screen = match &self.screen {
                Screen::Lesson(slug) => self
                    .course
                    .lesson(slug)
                    .map(|l| Screen::Module(l.module.clone()))
                    .unwrap_or(Screen::Map),
                Screen::Module(_) => Screen::Map,
                _ => Screen::Home,
            };
        }
    }

    fn on_open_lesson(&mut self, slug: String) {
        if self.settings.auto_download {
            if let Some(l) = self.course.lesson(&slug) {
                for s in l.samples.clone() {
                    self.downloads.ensure(&s);
                }
            }
        }
        self.settings.last_lesson = Some(slug);
    }

    /// The lesson the Continue button opens: the last one if unfinished,
    /// else the first unfinished lesson on the chosen path.
    pub fn continue_target(&self) -> Option<String> {
        if let Some(last) = &self.settings.last_lesson {
            if self.course.lesson(last).is_some() && !self.progress.lesson(last).completed {
                return Some(last.clone());
            }
        }
        let path = self
            .course
            .path(&self.settings.path)
            .or_else(|| self.course.paths.first())?;
        path.lessons
            .iter()
            .find(|s| !self.progress.lesson(s).completed)
            .cloned()
    }

    // ----- progress -------------------------------------------------------

    pub fn record(&mut self, event: Event) {
        let rewards = self.progress.record(event);
        if !rewards.is_empty() {
            self.celebrate.handle(&rewards);
            if let Err(e) = self.progress.save() {
                self.flash(format!("Could not save progress: {e}"), false);
            }
        }
        self.summary = self.progress.summary();
    }

    /// Re-read the summary after the progress changed outside `record`.
    pub fn refresh_summary(&mut self) {
        self.summary = self.progress.summary();
    }

    pub fn complete_lesson(&mut self, slug: &str) {
        if self.progress.lesson(slug).completed {
            return;
        }
        self.record(Event::LessonCompleted {
            lesson: slug.to_string(),
        });
        self.celebrate.burst(120);
    }

    /// (completed lessons, total) for a module.
    pub fn module_progress(&self, module: &str) -> (usize, usize) {
        let mut done = 0;
        let mut total = 0;
        for l in self.course.lessons_in(module) {
            total += 1;
            if self.progress.lesson(&l.slug).completed {
                done += 1;
            }
        }
        (done, total)
    }

    /// Combined download state of a lesson's samples.
    pub fn lesson_download_state(&self, slug: &str) -> Option<DownloadState> {
        let l = self.course.lesson(slug)?;
        if l.samples.is_empty() {
            return None;
        }
        let states: Vec<DownloadState> =
            l.samples.iter().map(|s| self.downloads.state(s)).collect();
        if let Some(f) = states
            .iter()
            .find(|s| matches!(s, DownloadState::Failed { .. }))
        {
            return Some(f.clone());
        }
        if states.iter().all(|s| s.is_ready()) {
            return states.into_iter().next();
        }
        let fractions: Vec<f32> = states
            .iter()
            .map(|s| match s {
                DownloadState::Ready { .. } => 1.0,
                DownloadState::Downloading { fraction } => *fraction,
                _ => 0.0,
            })
            .collect();
        if states
            .iter()
            .any(|s| matches!(s, DownloadState::Downloading { .. }))
        {
            let avg = fractions.iter().sum::<f32>() / fractions.len() as f32;
            return Some(DownloadState::Downloading { fraction: avg });
        }
        if states.contains(&DownloadState::Queued) {
            return Some(DownloadState::Queued);
        }
        Some(DownloadState::NotStarted)
    }

    pub fn os(&mut self, action: OsAction) {
        self.os_actions.push(action);
    }

    pub fn flash(&mut self, text: impl Into<String>, ok: bool) {
        self.ui.flash = Some((text.into(), ok));
    }

    // ----- notes ----------------------------------------------------------

    fn notes_path(&self, slug: &str) -> PathBuf {
        self.data_dir.join("notes").join(format!("{slug}.md"))
    }

    pub fn notes_mut(&mut self, slug: &str) -> &mut String {
        if !self.ui.notes.contains_key(slug) {
            let text = std::fs::read_to_string(self.notes_path(slug)).unwrap_or_default();
            self.ui.notes.insert(slug.to_string(), text);
        }
        self.ui.notes.get_mut(slug).expect("inserted above")
    }

    pub fn save_notes(&mut self, slug: &str) {
        let Some(text) = self.ui.notes.get(slug).cloned() else {
            return;
        };
        let path = self.notes_path(slug);
        let res = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(&path, text));
        if let Err(e) = res {
            self.flash(format!("Could not save notes: {e}"), false);
        }
    }

    // ----- frame ----------------------------------------------------------

    fn apply_theme(&mut self, ctx: &egui::Context) {
        if self.theme_applied == Some(self.settings.theme) {
            return;
        }
        let pref = match self.settings.theme {
            ThemeChoice::System => egui::ThemePreference::System,
            ThemeChoice::Light => egui::ThemePreference::Light,
            ThemeChoice::Dark => egui::ThemePreference::Dark,
        };
        ctx.set_theme(pref);
        ctx.global_style_mut(|s| {
            s.spacing.item_spacing = egui::vec2(8.0, 6.0);
            s.spacing.button_padding = egui::vec2(10.0, 4.0);
        });
        self.theme_applied = Some(self.settings.theme);
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let sc = |m: Modifiers, k: Key| KeyboardShortcut::new(m, k);
        let pressed = |s: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&s));
        let tabs = [
            (Key::Num1, Screen::Home),
            (Key::Num2, Screen::Map),
            (Key::Num3, Screen::Stats),
            (Key::Num4, Screen::Badges),
            (Key::Num5, Screen::Settings),
        ];
        for (k, s) in tabs {
            if pressed(sc(Modifiers::COMMAND, k)) {
                self.go(s);
            }
        }
        if pressed(sc(Modifiers::ALT, Key::ArrowLeft))
            || (!typing
                && self.celebrate.cards.is_empty()
                && pressed(sc(Modifiers::NONE, Key::Escape)))
        {
            self.back();
        }
        if pressed(sc(Modifiers::COMMAND, Key::F)) {
            self.go(Screen::Map);
            self.ui.focus_search = true;
        }
        if let Screen::Lesson(slug) = self.screen.clone() {
            if pressed(sc(Modifiers::COMMAND, Key::ArrowRight)) {
                if let Some(n) = self.course.next_lesson(&slug) {
                    let s = n.slug.clone();
                    self.go(Screen::Lesson(s));
                }
            }
            if pressed(sc(Modifiers::COMMAND, Key::ArrowLeft)) {
                if let Some(p) = self.course.prev_lesson(&slug) {
                    let s = p.slug.clone();
                    self.go(Screen::Lesson(s));
                }
            }
            if pressed(sc(Modifiers::COMMAND, Key::Enter)) {
                self.complete_lesson(&slug);
            }
        }
    }

    /// Draw one frame. Used by eframe and by the headless tests.
    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.apply_theme(&ctx);
        self.celebrate.enabled = self.settings.celebrations;

        let dt = ctx.input(|i| i.unstable_dt).min(1.0);
        self.session_secs += dt;
        if self.session_secs >= 60.0 {
            self.session_secs -= 60.0;
            self.record(Event::SessionTick { seconds: 60 });
        }
        if self.downloads.tick() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if self.updates.poll() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }

        self.handle_keys(&ctx);

        self.top_bar(ui);
        self.nav_panel(ui);
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some((text, ok)) = self.ui.flash.clone() {
                let col = if ok { widgets::GOOD } else { widgets::BAD };
                ui.horizontal(|ui| {
                    ui.colored_label(col, text);
                    if ui.small_button("✖").clicked() {
                        self.ui.flash = None;
                    }
                });
            }
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt(screen_scroll_id(&self.screen))
                .show(ui, |ui| match self.screen.clone() {
                    Screen::Home => screens::home::show(self, ui),
                    Screen::Map => screens::map::show(self, ui),
                    Screen::Module(id) => screens::module::show(self, ui, &id),
                    Screen::Lesson(slug) => screens::lesson::show(self, ui, &slug),
                    Screen::Stats => screens::stats::show(self, ui),
                    Screen::Badges => screens::badges::show(self, ui),
                    Screen::Settings => screens::settings::show(self, ui),
                });
        });

        self.celebrate.show(&ctx);

        let actions = std::mem::take(&mut self.os_actions);
        if !self.dry_run {
            for a in actions {
                if let OsAction::OpenUrl(url) = &a {
                    if url.contains("youtube.com") {
                        if let Screen::Lesson(slug) = &self.screen {
                            let lesson = slug.clone();
                            self.record(Event::VideoOpened { lesson });
                        }
                    }
                }
                if let Err(e) = a.run() {
                    self.flash(e, false);
                }
            }
        } else {
            self.os_actions = actions;
        }
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("🔷 QS Trainer")
                        .size(18.0)
                        .strong()
                        .color(widgets::ACCENT),
                );
                ui.label(RichText::new("QUICKSURFACE course").weak());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let s = self.summary.clone();
                    ui.label(RichText::new(format!("{} XP", s.xp)).strong());
                    ui.add(
                        egui::ProgressBar::new(s.level_fraction())
                            .desired_width(140.0)
                            .fill(widgets::ACCENT)
                            .text(format!("Lv {} · {}", s.level, s.level_title)),
                    );
                    widgets::streak_label(ui, s.streak_days);
                    if let crate::update::UpdateStatus::Available { version, url } =
                        self.updates.status.clone()
                    {
                        let b = egui::Button::new(
                            RichText::new(format!("⬆ Update {version}")).color(widgets::GOOD),
                        );
                        if ui
                            .add(b)
                            .on_hover_text("Open the download page for the new installer")
                            .clicked()
                        {
                            self.os(OsAction::OpenUrl(url));
                        }
                    }
                });
            });
            ui.add_space(4.0);
        });
    }

    fn nav_panel(&mut self, ui: &mut Ui) {
        egui::Panel::left("nav")
            .resizable(false)
            .exact_size(150.0)
            .show(ui, |ui| {
                ui.add_space(8.0);
                let items = [
                    ("🏠  Home", Screen::Home),
                    ("🗺  Course", Screen::Map),
                    ("📈  Stats", Screen::Stats),
                    ("🏅  Badges", Screen::Badges),
                    ("⚙  Settings", Screen::Settings),
                ];
                for (label, target) in items {
                    let active = self.screen.nav_label() == target.nav_label();
                    let b = egui::Button::selectable(active, RichText::new(label).size(15.0))
                        .min_size(egui::vec2(ui.available_width(), 30.0));
                    if ui.add(b).clicked() {
                        self.go(target);
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Unofficial trainer.\nNot affiliated with QUICKSURFACE.")
                            .small()
                            .weak(),
                    );
                });
            });
    }
}

fn screen_scroll_id(s: &Screen) -> String {
    match s {
        Screen::Module(id) => format!("module-{id}"),
        Screen::Lesson(slug) => format!("lesson-{slug}"),
        other => format!("{other:?}"),
    }
}

impl eframe::App for TrainerApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, SETTINGS_KEY, &self.settings);
        if let Screen::Lesson(slug) = self.screen.clone() {
            self.save_notes(&slug);
        }
        let _ = self.progress.save();
    }
}
