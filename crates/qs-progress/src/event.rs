//! Learning events in, rewards out.

use serde::{Deserialize, Serialize};

pub const XP_STEP: u64 = 10;
pub const XP_LESSON: u64 = 100;
pub const XP_QUIZ: u64 = 20;
pub const XP_MODULE: u64 = 200;
/// Bonus for finishing a lesson with every step ticked and every quiz
/// question right on the first try.
pub const XP_PERFECT: u64 = 25;
/// Bonus for reaching the daily XP goal.
pub const XP_DAILY_GOAL: u64 = 30;
/// XP in one local day that meets the daily goal.
pub const DAILY_GOAL_XP: u64 = 100;

/// Seconds of app time in one local day after which the day counts as a
/// study day even without ticking anything.
pub const STUDY_DAY_SECONDS: u64 = 5 * 60;

/// Something the learner did. Step and question numbers start at 0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    StepChecked {
        lesson: String,
        step: u32,
    },
    StepUnchecked {
        lesson: String,
        step: u32,
    },
    LessonCompleted {
        lesson: String,
    },
    QuizAnswered {
        lesson: String,
        question: u32,
        correct: bool,
    },
    /// Time spent with the app open, sent every so often by the window.
    SessionTick {
        seconds: u32,
    },
    VideoOpened {
        lesson: String,
    },
    /// The window saw a flawless run through a finished lesson.
    PerfectLesson {
        lesson: String,
    },
}

/// Why XP was given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "for", rename_all = "snake_case")]
pub enum XpReason {
    Step { lesson: String, step: u32 },
    Lesson { lesson: String },
    Quiz { lesson: String, question: u32 },
    Module { module: String },
    Perfect { lesson: String },
    DailyGoal { day: chrono::NaiveDate },
}

/// Something worth celebrating in the window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Reward {
    XpGained {
        amount: u64,
        reason: XpReason,
    },
    LessonCompleted {
        lesson: String,
    },
    ModuleCompleted {
        module: String,
        title: String,
    },
    /// The streak grew (or started). `days` is the new length.
    StreakExtended {
        days: u32,
        best: u32,
    },
    /// A freeze covered a missed day.
    StreakFreezeUsed {
        day: chrono::NaiveDate,
    },
    /// Days were missed; the streak restarted at 1.
    StreakReset {
        previous: u32,
    },
    LevelUp {
        level: u32,
        title: String,
    },
    BadgeEarned {
        id: String,
        name: String,
        description: String,
        icon: String,
    },
}
