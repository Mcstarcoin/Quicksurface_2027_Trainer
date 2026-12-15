//! App state, navigation and the frame loop.

use std::collections::HashMap;
use std::path::PathBuf;

use egui::{Key, KeyboardShortcut, Modifiers, RichText, Ui};
use serde::{Deserialize, Serialize};

use crate::actions::OsAction;
use crate::backend::{Course, DownloadState, Downloader, Event, ProgressEngine, Summary};
use crate::celebrate::Celebrations;
use crate::screens;
use crate::sound::{Sfx, Sound};
use crate::theme::{self, Accent};
use crate::widgets;

pub const SETTINGS_KEY: &str = "qs-gui-settings";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeChoice {
    System,
    Light,
    /// The dark "chalkboard" look (default).
    #[default]
    Dark,
}

/// How a lesson's steps are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LessonView {
    /// One step at a time, with a track of dots and a finish screen.
    #[default]
    Guided,
    /// Every step as a ticked list.
    Checklist,
}

/// Bumped when a new look should replace old saved look settings once.
pub const LOOK_VERSION: u32 = 2;

pub const MIN_ZOOM: f32 = 0.6;
pub const MAX_ZOOM: f32 = 3.0;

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
    /// Text and UI size on top of the monitor's own scaling (1.0 = 100%).
    pub ui_scale: f32,
    pub sound: bool,
    /// 0..=1
    pub volume: f32,
    pub accent: Accent,
    pub lesson_view: LessonView,
    /// Missing in files saved before the new look, so it reads as 0 there.
    #[serde(default)]
    pub look_version: u32,
}

impl Settings {
    /// Move settings saved by an older version to the new look once.
    pub fn migrate(&mut self) {
        if self.look_version < LOOK_VERSION {
            self.theme = ThemeChoice::Dark;
            self.look_version = LOOK_VERSION;
        }
        if !self.ui_scale.is_finite() || self.ui_scale <= 0.0 {
            self.ui_scale = 1.0;
        }
        self.ui_scale = self.ui_scale.clamp(MIN_ZOOM, MAX_ZOOM);
        self.volume = self.volume.clamp(0.0, 1.0);
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::Dark,
            data_dir: String::new(),
            quicksurface_exe: String::new(),
            auto_download: true,
            celebrations: true,
            check_updates: true,
            path: "beginner".into(),
            last_lesson: None,
            ui_scale: 1.0,
            sound: true,
            volume: 0.7,
            accent: Accent::Blue,
            lesson_view: LessonView::Guided,
            look_version: LOOK_VERSION,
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
    /// Guided view: which stage of each lesson is showing.
    pub stage: HashMap<String, usize>,
}

/// Steps ticked in quick succession build a combo.
#[derive(Default)]
pub struct Combo {
    pub count: u32,
    /// App clock (seconds) of the last tick.
    pub last: f64,
}

impl Combo {
    /// Seconds between ticks that keep a combo going.
    pub const WINDOW: f64 = 45.0;

    pub fn hit(&mut self, now: f64) -> u32 {
        if self.count > 0 && now - self.last <= Self::WINDOW {
            self.count += 1;
        } else {
            self.count = 1;
        }
        self.last = now;
        self.count
    }

    /// The combo if it is still alive.
    pub fn live(&self, now: f64) -> u32 {
        if now - self.last <= Self::WINDOW {
            self.count
        } else {
            0
        }
    }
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
    pub sound: Sound,
    pub combo: Combo,
    /// Seconds since the window opened (egui's clock).
    pub clock: f64,
    /// Where the pointer was last seen, for floating "+10 XP" text.
    pointer: Option<egui::Pos2>,
    session_secs: f32,
    theme_applied: Option<(ThemeChoice, Accent)>,
    fonts_installed: bool,
    applied_zoom: f32,
    summary: Summary,
}

pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+1 … Ctrl+5", "Home, Course, Stats, Badges, Settings"),
    (
        "Ctrl + / Ctrl − / Ctrl+0",
        "Bigger, smaller, normal text size",
    ),
    ("Ctrl + mouse wheel", "Zoom text and UI"),
    ("Enter", "Guided lesson: done, next step"),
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
        let mut settings = settings;
        settings.migrate();
        let mut celebrate = Celebrations::default();
        celebrate.enabled = settings.celebrations;
        let sound = Sound::new(settings.sound, settings.volume);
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
            sound,
            combo: Combo::default(),
            clock: 0.0,
            pointer: None,
            session_secs: 0.0,
            theme_applied: None,
            fonts_installed: false,
            applied_zoom: 1.0,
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
        self.sound.play(Sfx::Click);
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
        let mut sfx = match &event {
            Event::StepChecked { .. } => {
                let combo = self.combo.hit(self.clock);
                if combo >= 3 && matches!(combo, 3 | 5 | 8 | 12 | 20) {
                    self.celebrate.toast(format!("🔥 Combo ×{combo}!"));
                }
                Some(Sfx::Step { combo })
            }
            Event::StepUnchecked { .. } => Some(Sfx::Uncheck),
            Event::QuizAnswered { correct: true, .. } => Some(Sfx::Correct),
            Event::QuizAnswered { correct: false, .. } => Some(Sfx::Wrong),
            Event::LessonCompleted { .. } => Some(Sfx::LessonDone),
            Event::PerfectLesson { .. } => Some(Sfx::Bonus),
            Event::SessionTick { .. } | Event::VideoOpened { .. } => None,
        };
        let rewards = self.progress.record(event);
        // The biggest reward decides the sound.
        for r in &rewards {
            let s = match r {
                crate::backend::Reward::LevelUp { .. } => Sfx::LevelUp,
                crate::backend::Reward::Badge(_) => Sfx::Badge,
                crate::backend::Reward::Xp { reason, .. }
                    if reason == crate::progress::REASON_DAILY_GOAL
                        || reason == crate::progress::REASON_PERFECT =>
                {
                    Sfx::Bonus
                }
                crate::backend::Reward::Streak { days } if *days > 1 => Sfx::Streak,
                _ => continue,
            };
            if sfx_rank(s) > sfx.map_or(0, sfx_rank) {
                sfx = Some(s);
            }
        }
        if let Some(s) = sfx {
            self.sound.play(s);
        }
        if !rewards.is_empty() {
            let xp: i32 = rewards
                .iter()
                .map(|r| match r {
                    crate::backend::Reward::Xp { amount, .. } => *amount,
                    _ => 0,
                })
                .sum();
            if xp > 0 {
                if let Some(p) = self.pointer {
                    self.celebrate.float(p, format!("+{xp} XP"));
                }
            }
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
        if let Some(l) = self.course.lesson(slug) {
            let (steps, questions) = (l.steps.len(), l.quiz.len());
            if self.progress.lesson(slug).is_flawless(steps, questions) {
                self.record(Event::PerfectLesson {
                    lesson: slug.to_string(),
                });
            }
        }
        self.celebrate.burst(120);
    }

    /// Today's XP and the daily goal.
    pub fn daily_goal(&self) -> (u32, u32) {
        let today = chrono::Local::now().date_naive();
        let xp = self.summary.xp_by_day.get(&today).copied().unwrap_or(0);
        (xp, qs_progress::event::DAILY_GOAL_XP as u32)
    }

    /// Accents unlocked at the current level.
    pub fn accent_unlocked(&self, a: Accent) -> bool {
        self.summary.level >= a.unlock_level()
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
        if !self.fonts_installed {
            theme::install_fonts(ctx);
            self.fonts_installed = true;
        }
        if !self.accent_unlocked(self.settings.accent) && self.summary.level > 0 {
            self.settings.accent = Accent::Blue;
        }
        let want = (self.settings.theme, self.settings.accent);
        if self.theme_applied != Some(want) {
            let pref = match self.settings.theme {
                ThemeChoice::System => egui::ThemePreference::System,
                ThemeChoice::Light => egui::ThemePreference::Light,
                ThemeChoice::Dark => egui::ThemePreference::Dark,
            };
            ctx.set_theme(pref);
            theme::apply(ctx, self.settings.accent);
            self.theme_applied = Some(want);
        }
        theme::sync_mode(ctx);
    }

    /// Keep the zoom factor and the saved text size in step. Ctrl +/−/0
    /// (handled by egui) and Ctrl + mouse wheel both change it.
    fn apply_zoom(&mut self, ctx: &egui::Context) {
        let current = ctx.zoom_factor();
        if (current - self.applied_zoom).abs() > 1e-3 {
            // Changed by egui's own keyboard shortcuts.
            self.settings.ui_scale = current;
            self.applied_zoom = current;
        }
        let wheel = ctx.input(|i| {
            if i.modifiers.command {
                i.zoom_delta()
            } else {
                1.0
            }
        });
        if (wheel - 1.0).abs() > 1e-4 {
            self.settings.ui_scale *= wheel;
        }
        self.settings.ui_scale = self.settings.ui_scale.clamp(MIN_ZOOM, MAX_ZOOM);
        if (self.settings.ui_scale - self.applied_zoom).abs() > 1e-3 {
            ctx.set_zoom_factor(self.settings.ui_scale);
            self.applied_zoom = self.settings.ui_scale;
        }
    }

    /// Step the text size up or down by 10%.
    pub fn zoom_by(&mut self, steps: i32) {
        let pct = (self.settings.ui_scale * 10.0).round() as i32 + steps;
        self.settings.ui_scale = (pct as f32 / 10.0).clamp(MIN_ZOOM, MAX_ZOOM);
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
        self.apply_zoom(&ctx);
        self.celebrate.enabled = self.settings.celebrations;
        self.sound.enabled = self.settings.sound;
        self.sound.volume = self.settings.volume;
        self.clock = ctx.input(|i| i.time);
        if let Some(p) = ctx.input(|i| i.pointer.latest_pos()) {
            self.pointer = Some(p);
        }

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
        let frame = egui::Frame::central_panel(ui.style())
            .fill(ui.visuals().panel_fill)
            .inner_margin(egui::Margin {
                left: 28,
                right: 20,
                top: 12,
                bottom: 0,
            });
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            theme::number_plane(ui, ui.max_rect().expand(40.0));
            if let Some((text, ok)) = self.ui.flash.clone() {
                let col = if ok { widgets::good() } else { widgets::bad() };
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
                .show(ui, |ui| {
                    // Keep cards clear of the scroll bar, and lines readable
                    // on very wide monitors.
                    let w = (ui.available_width() - 18.0).min(1240.0);
                    ui.set_max_width(w);
                    match self.screen.clone() {
                        Screen::Home => screens::home::show(self, ui),
                        Screen::Map => screens::map::show(self, ui),
                        Screen::Module(id) => screens::module::show(self, ui, &id),
                        Screen::Lesson(slug) => screens::lesson::show(self, ui, &slug),
                        Screen::Stats => screens::stats::show(self, ui),
                        Screen::Badges => screens::badges::show(self, ui),
                        Screen::Settings => screens::settings::show(self, ui),
                    }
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
        let frame = egui::Frame::new()
            .fill(theme::panel_fill())
            .inner_margin(egui::Margin::symmetric(16, 8));
        egui::Panel::top("top").frame(frame).show(ui, |ui| {
            ui.horizontal(|ui| {
                let s = self.summary.clone();
                let here = match &self.screen {
                    Screen::Module(id) => self
                        .course
                        .module(id)
                        .map_or("Course".to_string(), |m| m.title.clone()),
                    Screen::Lesson(slug) => self
                        .course
                        .lesson(slug)
                        .and_then(|l| self.course.module(&l.module))
                        .map_or("Course".to_string(), |m| m.title.clone()),
                    other => other.nav_label().to_string(),
                };
                ui.label(theme::title(ui, here, 17.0).color(widgets::accent()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Right to left: sound, zoom, XP, level, goal, streak.
                    let icon = if self.settings.sound { "🔊" } else { "🔇" };
                    if ui
                        .add(egui::Button::new(icon).frame(false))
                        .on_hover_text(if self.settings.sound {
                            "Sound on (click to mute)"
                        } else {
                            "Sound off (click to unmute)"
                        })
                        .clicked()
                    {
                        self.settings.sound = !self.settings.sound;
                        self.sound.enabled = self.settings.sound;
                        self.sound.play(Sfx::Click);
                    }
                    ui.separator();
                    if ui
                        .small_button("A+")
                        .on_hover_text("Bigger text (Ctrl +)")
                        .clicked()
                    {
                        self.zoom_by(1);
                    }
                    let pct = format!("{:.0}%", self.settings.ui_scale * 100.0);
                    if ui
                        .add(egui::Button::new(RichText::new(pct).small()).frame(false))
                        .on_hover_text("Text and UI size. Click to reset to 100% (Ctrl+0)")
                        .clicked()
                    {
                        self.settings.ui_scale = 1.0;
                    }
                    if ui
                        .small_button("A−")
                        .on_hover_text("Smaller text (Ctrl −)")
                        .clicked()
                    {
                        self.zoom_by(-1);
                    }
                    ui.separator();
                    ui.label(RichText::new(format!("{} XP", s.xp)).strong());
                    ui.add(
                        egui::ProgressBar::new(s.level_fraction())
                            .desired_width(150.0)
                            .fill(widgets::accent())
                            .corner_radius(6.0)
                            .text(
                                RichText::new(format!(
                                    "Lv {}  ·  {} / {}",
                                    s.level, s.xp_into_level, s.xp_for_next_level
                                ))
                                .small(),
                            ),
                    )
                    .on_hover_text(format!("Level {} · {}", s.level, s.level_title));
                    let (today, goal) = self.daily_goal();
                    let frac = today as f32 / goal.max(1) as f32;
                    let col = if frac >= 1.0 {
                        widgets::good()
                    } else {
                        widgets::gold()
                    };
                    widgets::ring(ui, frac, 30.0, "", col).on_hover_text(format!(
                        "Daily goal: {today} / {goal} XP today. Reaching it gives +{} XP.",
                        qs_progress::event::XP_DAILY_GOAL
                    ));
                    widgets::streak_label(ui, s.streak_days);
                    if let crate::update::UpdateStatus::Available { version, url } =
                        self.updates.status.clone()
                    {
                        let b = egui::Button::new(
                            RichText::new(format!("⬆ Update {version}")).color(widgets::good()),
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
        });
    }

    fn nav_panel(&mut self, ui: &mut Ui) {
        let frame = egui::Frame::new()
            .fill(theme::panel_fill())
            .inner_margin(egui::Margin::symmetric(10, 12));
        egui::Panel::left("nav")
            .resizable(false)
            .exact_size(176.0)
            .frame(frame)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.label(theme::title(ui, "QS", 26.0).color(widgets::accent()));
                    ui.label(theme::title(ui, "Trainer", 22.0));
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.label(theme::aside(ui, "a QUICKSURFACE course", 13.0));
                });
                ui.add_space(14.0);
                let items = [
                    ("🏠", "Home", Screen::Home),
                    ("🗺", "Course", Screen::Map),
                    ("📈", "Stats", Screen::Stats),
                    ("🏅", "Badges", Screen::Badges),
                    ("⚙", "Settings", Screen::Settings),
                ];
                for (icon, label, target) in items {
                    let active = self.screen.nav_label() == target.nav_label();
                    if nav_item(ui, icon, label, active).clicked() {
                        self.go(target);
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Unofficial trainer.\nNot affiliated with QUICKSURFACE.")
                            .small()
                            .color(widgets::muted()),
                    );
                });
            });
    }
}

/// A sidebar entry: icon, label and an accent bar when active.
fn nav_item(ui: &mut Ui, icon: &str, label: &str, active: bool) -> egui::Response {
    let h = 38.0;
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let t = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered() || active, 0.15);
    let p = ui.painter();
    if t > 0.0 {
        let fill = if active {
            widgets::accent().gamma_multiply(0.16)
        } else {
            ui.visuals().widgets.hovered.bg_fill.gamma_multiply(t)
        };
        p.rect_filled(rect, 8.0, fill);
    }
    if active {
        let bar = egui::Rect::from_min_size(
            rect.left_top() + egui::vec2(0.0, 8.0),
            egui::vec2(3.0, h - 16.0),
        );
        p.rect_filled(bar, 2.0, widgets::accent());
    }
    let col = if active {
        widgets::accent()
    } else {
        ui.visuals().text_color()
    };
    p.text(
        rect.left_center() + egui::vec2(14.0, 0.0),
        egui::Align2::LEFT_CENTER,
        icon,
        egui::FontId::proportional(16.0),
        col,
    );
    p.text(
        rect.left_center() + egui::vec2(42.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(15.5),
        col,
    );
    resp
}

/// How big a moment a sound marks; the biggest one in a frame plays.
fn sfx_rank(s: Sfx) -> u8 {
    match s {
        Sfx::Click => 1,
        Sfx::Uncheck | Sfx::Step { .. } => 2,
        Sfx::Correct | Sfx::Wrong => 3,
        Sfx::Streak => 4,
        Sfx::LessonDone => 5,
        Sfx::Bonus => 6,
        Sfx::Badge => 7,
        Sfx::LevelUp => 8,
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
