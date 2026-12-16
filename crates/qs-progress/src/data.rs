//! The saved progress (`progress.json`).

use crate::course::CourseInfo;
use crate::event::{XP_DAILY_GOAL, XP_LESSON, XP_MODULE, XP_PERFECT, XP_QUIZ, XP_STEP};
use crate::streak::Streak;
use chrono::{DateTime, FixedOffset, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Bump when the file layout changes, and add a migration in [`ProgressData::migrate`].
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressData {
    pub schema_version: u32,
    #[serde(default)]
    pub lessons: BTreeMap<String, LessonProgress>,
    /// Module id → when it was finished.
    #[serde(default)]
    pub modules_completed: BTreeMap<String, DateTime<FixedOffset>>,
    /// Badge id → when it was earned.
    #[serde(default)]
    pub badges: BTreeMap<String, DateTime<FixedOffset>>,
    #[serde(default)]
    pub streak: Streak,
    /// Local calendar day → what happened that day.
    #[serde(default)]
    pub days: BTreeMap<NaiveDate, DayStats>,
}

impl Default for ProgressData {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            lessons: BTreeMap::new(),
            modules_completed: BTreeMap::new(),
            badges: BTreeMap::new(),
            streak: Streak::default(),
            days: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonProgress {
    /// Steps ticked now.
    #[serde(default)]
    pub checked: BTreeSet<u32>,
    /// Steps that have ever been ticked (XP is given once per step).
    #[serde(default)]
    pub rewarded_steps: BTreeSet<u32>,
    #[serde(default)]
    pub completed_at: Option<DateTime<FixedOffset>>,
    #[serde(default)]
    pub quiz: BTreeMap<u32, QuizRecord>,
    #[serde(default)]
    pub video_opens: u32,
    /// Finished flawlessly (bonus XP given once).
    #[serde(default)]
    pub perfect: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuizRecord {
    pub attempts: u32,
    pub correct: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayStats {
    #[serde(default)]
    pub xp: u64,
    #[serde(default)]
    pub seconds: u64,
    #[serde(default)]
    pub events: u32,
    /// Counted towards the streak.
    #[serde(default)]
    pub studied: bool,
    /// The daily XP goal was reached (bonus XP given once per day).
    #[serde(default)]
    pub goal_met: bool,
}

impl ProgressData {
    /// Upgrade an older file in place. Returns an error for a newer file.
    pub fn migrate(&mut self) -> Result<(), u32> {
        if self.schema_version > SCHEMA_VERSION {
            return Err(self.schema_version);
        }
        // Version 1 is the first layout; future migrations go here.
        self.schema_version = SCHEMA_VERSION;
        Ok(())
    }

    pub fn is_completed(&self, slug: &str) -> bool {
        self.lessons
            .get(slug)
            .is_some_and(|l| l.completed_at.is_some())
    }

    /// Mark a lesson done when an older lesson merged into it was done, so
    /// progress from before lessons were combined carries over.
    pub fn carry_over_renamed(&mut self, course: &CourseInfo) {
        for (old, new) in &course.renamed {
            let Some(at) = self.lessons.get(old).and_then(|l| l.completed_at) else {
                continue;
            };
            let lp = self.lessons.entry(new.clone()).or_default();
            lp.completed_at.get_or_insert(at);
        }
    }

    /// Distinct finished lessons (a shared video counts once). Old slugs
    /// count as the lesson they were merged into; slugs no longer in the
    /// course are left out.
    pub fn completed_lessons(&self, course: &CourseInfo) -> BTreeSet<String> {
        let current = course.distinct_lessons();
        self.lessons
            .iter()
            .filter(|(_, l)| l.completed_at.is_some())
            .map(|(slug, _)| course.canonical(slug))
            .filter(|c| current.contains(c))
            .collect()
    }

    pub fn module_done_count(&self, course: &CourseInfo, module: &str) -> (usize, usize) {
        match course.module(module) {
            None => (0, 0),
            Some(m) => {
                let done = m
                    .lessons
                    .iter()
                    .filter(|l| self.is_completed(&l.slug))
                    .count();
                (done, m.lessons.len())
            }
        }
    }

    pub fn module_is_complete(&self, course: &CourseInfo, module: &str) -> bool {
        let (done, total) = self.module_done_count(course, module);
        total > 0 && done == total
    }

    pub fn quiz_correct(&self) -> usize {
        self.lessons
            .values()
            .flat_map(|l| l.quiz.values())
            .filter(|q| q.correct)
            .count()
    }

    pub fn quiz_answered(&self) -> usize {
        self.lessons.values().map(|l| l.quiz.len()).sum()
    }

    pub fn videos_opened(&self) -> u64 {
        self.lessons
            .values()
            .map(|l| u64::from(l.video_opens))
            .sum()
    }

    pub fn perfect_lessons(&self) -> usize {
        self.lessons.values().filter(|l| l.perfect).count()
    }

    pub fn daily_goals_met(&self) -> usize {
        self.days.values().filter(|d| d.goal_met).count()
    }

    pub fn seconds_studied(&self) -> u64 {
        self.days.values().map(|d| d.seconds).sum()
    }

    pub fn study_days(&self) -> impl Iterator<Item = NaiveDate> + '_ {
        self.days.iter().filter(|(_, d)| d.studied).map(|(k, _)| *k)
    }

    /// Total XP, worked out from what was done so it can never drift.
    pub fn total_xp(&self, course: &CourseInfo) -> u64 {
        let steps: u64 = self
            .lessons
            .values()
            .map(|l| l.rewarded_steps.len() as u64)
            .sum();
        steps * XP_STEP
            + self.completed_lessons(course).len() as u64 * XP_LESSON
            + self.quiz_correct() as u64 * XP_QUIZ
            + self.modules_completed.len() as u64 * XP_MODULE
            + self.perfect_lessons() as u64 * XP_PERFECT
            + self.daily_goals_met() as u64 * XP_DAILY_GOAL
    }

    /// Fold another progress file into this one. Nothing already done is lost:
    /// ticks, completions, quiz answers and badges are combined, the earliest
    /// date wins, and the streak is rebuilt from the combined study days.
    pub fn merge(&mut self, other: &ProgressData) {
        for (slug, theirs) in &other.lessons {
            let mine = self.lessons.entry(slug.clone()).or_default();
            mine.checked.extend(theirs.checked.iter().copied());
            mine.rewarded_steps
                .extend(theirs.rewarded_steps.iter().copied());
            mine.completed_at = earliest(mine.completed_at, theirs.completed_at);
            for (q, rec) in &theirs.quiz {
                let m = mine.quiz.entry(*q).or_default();
                m.attempts = m.attempts.max(rec.attempts);
                m.correct |= rec.correct;
            }
            mine.video_opens = mine.video_opens.max(theirs.video_opens);
            mine.perfect |= theirs.perfect;
        }
        merge_dates(&mut self.modules_completed, &other.modules_completed);
        merge_dates(&mut self.badges, &other.badges);
        for (day, theirs) in &other.days {
            let mine = self.days.entry(*day).or_default();
            mine.xp = mine.xp.max(theirs.xp);
            mine.seconds = mine.seconds.max(theirs.seconds);
            mine.events = mine.events.max(theirs.events);
            mine.studied |= theirs.studied;
            mine.goal_met |= theirs.goal_met;
        }
        let best = self.streak.best.max(other.streak.best);
        self.streak = Streak::replay(self.study_days().collect::<Vec<_>>());
        self.streak.best = self.streak.best.max(best);
    }
}

fn earliest<T: Ord + Copy>(a: Option<T>, b: Option<T>) -> Option<T> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, y) => x.or(y),
    }
}

fn merge_dates(
    mine: &mut BTreeMap<String, DateTime<FixedOffset>>,
    theirs: &BTreeMap<String, DateTime<FixedOffset>>,
) {
    for (k, v) in theirs {
        mine.entry(k.clone())
            .and_modify(|m| *m = (*m).min(*v))
            .or_insert(*v);
    }
}
