//! The seam between the window and the three engine crates.
//!
//! The window only talks to the types and traits in this file. Course content
//! comes from `qs-catalog` ([`crate::catalog`]), progress from `qs-progress`
//! ([`crate::progress`]) and sample downloads from `qs-fetch`
//! ([`crate::fetch`]). The tests swap in network-free stubs ([`crate::stub`]).
//!
//! The shapes follow the content contract in the software plan.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use chrono::NaiveDate;

// ---------------------------------------------------------------------------
// Course content (mirrors `qs-catalog`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Difficulty {
    Beginner,
    Intermediate,
    Advanced,
}

impl Difficulty {
    pub fn label(self) -> &'static str {
        match self {
            Difficulty::Beginner => "Beginner",
            Difficulty::Intermediate => "Intermediate",
            Difficulty::Advanced => "Advanced",
        }
    }
}

/// How finished a lesson's written content is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentStatus {
    Stub,
    Draft,
    Verified,
}

#[derive(Clone, Debug, Default)]
pub struct Step {
    pub title: String,
    pub body: String,
    pub menu_path: String,
    pub expect: String,
    pub tip: String,
    /// "mm:ss" or "h:mm:ss", empty when the step has no timestamp.
    pub video_at: String,
    /// The video this step's timestamp belongs to.
    pub youtube_id: Option<String>,
    /// Index into the lesson's parts, when the lesson has parts.
    pub part: Option<usize>,
}

/// One official tutorial covered by a lesson that combines several.
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub title: String,
    pub youtube_id: String,
    pub official_url: String,
    pub minutes: u32,
}

#[derive(Clone, Debug, Default)]
pub struct QuizQuestion {
    pub q: String,
    pub choices: Vec<String>,
    pub answer: usize,
}

#[derive(Clone, Debug)]
pub struct Lesson {
    pub slug: String,
    pub title: String,
    pub module: String,
    pub site_group: String,
    pub order: u32,
    /// Stated length in minutes, 0 when the site does not say.
    pub minutes: u32,
    pub difficulty: Difficulty,
    pub summary: String,
    pub official_url: String,
    pub youtube_id: Option<String>,
    /// The official tutorials this lesson covers; empty for a one-video lesson.
    pub parts: Vec<Part>,
    pub tools: Vec<String>,
    pub samples: Vec<String>,
    pub builtin_example: String,
    pub prereqs: Vec<String>,
    pub status: ContentStatus,
    /// Note about QUICKSURFACE versions, empty if none.
    pub version_note: String,
    pub steps: Vec<Step>,
    pub quiz: Vec<QuizQuestion>,
}

#[derive(Clone, Debug)]
pub struct Module {
    pub id: String,
    pub title: String,
    pub number: usize,
    pub description: String,
}

#[derive(Clone, Debug)]
pub struct Sample {
    pub id: String,
    pub urls: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct LearningPath {
    pub id: String,
    pub title: String,
    pub description: String,
    /// Lesson slugs in study order.
    pub lessons: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Course {
    pub modules: Vec<Module>,
    pub lessons: Vec<Lesson>,
    pub samples: Vec<Sample>,
    pub paths: Vec<LearningPath>,
}

impl Course {
    pub fn module(&self, id: &str) -> Option<&Module> {
        self.modules.iter().find(|m| m.id == id)
    }

    pub fn lesson(&self, slug: &str) -> Option<&Lesson> {
        self.lessons.iter().find(|l| l.slug == slug)
    }

    pub fn path(&self, id: &str) -> Option<&LearningPath> {
        self.paths.iter().find(|p| p.id == id)
    }

    pub fn lessons_in<'a>(&'a self, module: &'a str) -> impl Iterator<Item = &'a Lesson> + 'a {
        self.lessons.iter().filter(move |l| l.module == module)
    }

    /// Index of a lesson in course order.
    fn index_of(&self, slug: &str) -> Option<usize> {
        self.lessons.iter().position(|l| l.slug == slug)
    }

    pub fn next_lesson(&self, slug: &str) -> Option<&Lesson> {
        self.index_of(slug).and_then(|i| self.lessons.get(i + 1))
    }

    pub fn prev_lesson(&self, slug: &str) -> Option<&Lesson> {
        self.index_of(slug)
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| self.lessons.get(i))
    }

    /// Case-insensitive search over title, summary, tools and module title.
    pub fn search(&self, query: &str) -> Vec<&Lesson> {
        let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
        if words.is_empty() {
            return Vec::new();
        }
        self.lessons
            .iter()
            .filter(|l| {
                let module = self.module(&l.module).map_or("", |m| m.title.as_str());
                let hay = format!(
                    "{} {} {} {} {}",
                    l.title,
                    l.summary,
                    l.tools.join(" "),
                    module,
                    l.site_group
                )
                .to_lowercase();
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .collect()
    }

    pub fn module_minutes(&self, module: &str) -> u32 {
        self.lessons_in(module).map(|l| l.minutes).sum()
    }
}

// ---------------------------------------------------------------------------
// Sample downloads (mirrors `qs-fetch`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum DownloadState {
    NotStarted,
    Queued,
    Downloading { fraction: f32 },
    Ready { folder: PathBuf },
    Failed { error: String },
}

impl DownloadState {
    pub fn is_ready(&self) -> bool {
        matches!(self, DownloadState::Ready { .. })
    }
}

/// What the window needs from the downloader.
///
/// `qs-fetch` exposes `Fetcher::ensure(id) -> Stream<Progress>`; its adapter
/// runs that stream on a background runtime and reports through `state`.
pub trait Downloader {
    /// Start (or keep) fetching a sample; returns at once.
    fn ensure(&mut self, sample_id: &str);
    /// Current state of a sample.
    fn state(&self, sample_id: &str) -> DownloadState;
    /// Where a sample unzips to, whether or not it is there yet.
    fn folder(&self, sample_id: &str) -> PathBuf;
    /// Advance internal state; true while anything is still in flight.
    fn tick(&mut self) -> bool;
}

// ---------------------------------------------------------------------------
// Progress and rewards (mirrors `qs-progress`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    StepChecked {
        lesson: String,
        step: usize,
    },
    StepUnchecked {
        lesson: String,
        step: usize,
    },
    LessonCompleted {
        lesson: String,
    },
    QuizAnswered {
        lesson: String,
        question: usize,
        correct: bool,
    },
    SessionTick {
        seconds: u32,
    },
    VideoOpened {
        lesson: String,
    },
    /// Every step ticked and every quiz answer right on the first try.
    PerfectLesson {
        lesson: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reward {
    Xp {
        amount: i32,
        reason: String,
    },
    LevelUp {
        level: u32,
        title: String,
    },
    Badge(BadgeInfo),
    Streak {
        days: u32,
    },
    /// Anything else worth a toast (module finished, streak freeze used…).
    Note(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct BadgeInfo {
    pub id: String,
    pub title: String,
    pub description: String,
    pub icon: String,
}

#[derive(Clone, Debug)]
pub struct BadgeState {
    pub info: BadgeInfo,
    pub earned_on: Option<NaiveDate>,
}

#[derive(Clone, Debug, Default)]
pub struct LessonProgress {
    pub steps_checked: BTreeSet<usize>,
    pub completed: bool,
    /// question index -> answered correctly
    pub quiz: BTreeMap<usize, bool>,
    /// question index -> how many tries it took so far
    pub quiz_attempts: BTreeMap<usize, u32>,
    /// Finished flawlessly (bonus given).
    pub perfect: bool,
}

impl LessonProgress {
    /// 0 to 3 stars: finished, every step ticked, flawless.
    pub fn stars(&self, steps: usize) -> u8 {
        if !self.completed {
            return 0;
        }
        let all_steps = steps > 0 && self.steps_checked.len() >= steps;
        1 + u8::from(all_steps || self.perfect) + u8::from(self.perfect)
    }

    /// Would finishing now count as flawless?
    pub fn is_flawless(&self, steps: usize, questions: usize) -> bool {
        steps > 0
            && (0..steps).all(|i| self.steps_checked.contains(&i))
            && (0..questions)
                .all(|q| self.quiz.get(&q) == Some(&true) && self.quiz_attempts.get(&q) == Some(&1))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub xp: u32,
    pub level: u32,
    pub level_title: String,
    pub xp_into_level: u32,
    pub xp_for_next_level: u32,
    pub streak_days: u32,
    pub best_streak: u32,
    pub lessons_completed: usize,
    pub minutes_in_app: u32,
    pub videos_opened: u32,
    /// Stated video minutes of completed lessons.
    pub video_minutes_done: u32,
    pub badges: Vec<BadgeState>,
    pub study_days: BTreeSet<NaiveDate>,
    pub xp_by_day: BTreeMap<NaiveDate, u32>,
}

impl Summary {
    pub fn level_fraction(&self) -> f32 {
        if self.xp_for_next_level == 0 {
            1.0
        } else {
            self.xp_into_level as f32 / self.xp_for_next_level as f32
        }
    }
}

/// What the window needs from the progress engine.
pub trait ProgressEngine {
    fn record(&mut self, event: Event) -> Vec<Reward>;
    fn summary(&self) -> Summary;
    fn lesson(&self, slug: &str) -> LessonProgress;
    /// Persist to disk. Errors are reported, not fatal.
    fn save(&mut self) -> Result<(), String>;
    fn export_json(&self) -> String;
    /// Merge exported progress; returns rewards the merge earns.
    fn import_json(&mut self, json: &str) -> Result<Vec<Reward>, String>;
}
