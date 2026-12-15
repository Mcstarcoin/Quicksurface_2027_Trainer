//! Summary (for the home screen and the CLI) and stats (for the stats page).

use crate::badges::BadgeDef;
use crate::levels::LevelInfo;
use crate::store::ProgressStore;
use chrono::{DateTime, Datelike, Duration, FixedOffset, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EarnedBadge {
    pub badge: BadgeDef,
    pub earned_at: DateTime<FixedOffset>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub level: LevelInfo,
    /// Streak as it stands today (0 if it has lapsed).
    pub streak: u32,
    pub best_streak: u32,
    pub studied_today: bool,
    pub freeze_available: bool,
    pub lessons_done: usize,
    pub lessons_total: usize,
    pub modules_done: usize,
    pub modules_total: usize,
    pub badges: Vec<EarnedBadge>,
    pub badges_total: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleStats {
    pub id: String,
    pub title: String,
    pub done: usize,
    pub total: usize,
}

impl ModuleStats {
    pub fn percent(&self) -> u32 {
        (self.done * 100).checked_div(self.total).unwrap_or(0) as u32
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeatCell {
    pub date: NaiveDate,
    pub xp: u64,
    pub studied: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stats {
    pub modules: Vec<ModuleStats>,
    pub lessons_done: usize,
    pub lessons_total: usize,
    /// Stated video minutes of finished lessons.
    pub video_minutes_done: u64,
    pub minutes_studied: u64,
    pub quiz_correct: usize,
    pub quiz_answered: usize,
    pub videos_opened: u64,
    /// XP earned per local day, oldest first (days with activity only).
    pub xp_by_day: Vec<(NaiveDate, u64)>,
    pub study_days: Vec<NaiveDate>,
}

impl ProgressStore {
    pub fn summary(&self) -> Summary {
        self.summary_on(Local::now().date_naive())
    }

    pub fn summary_on(&self, today: NaiveDate) -> Summary {
        let d = self.data();
        let course = self.course();
        let mut badges: Vec<EarnedBadge> = self
            .badges()
            .iter()
            .filter_map(|b| {
                d.badges.get(&b.id).map(|at| EarnedBadge {
                    badge: b.clone(),
                    earned_at: *at,
                })
            })
            .collect();
        badges.sort_by_key(|b| b.earned_at);
        Summary {
            level: LevelInfo::for_xp(self.total_xp()),
            streak: d.streak.current_on(today),
            best_streak: d.streak.best,
            studied_today: d.days.get(&today).is_some_and(|x| x.studied),
            freeze_available: d.streak.freeze_available(today),
            lessons_done: d.completed_lessons(course).len(),
            lessons_total: course.distinct_lessons().len(),
            modules_done: d.modules_completed.len(),
            modules_total: course.modules.len(),
            badges,
            badges_total: self.badges().len(),
        }
    }

    pub fn stats(&self) -> Stats {
        let d = self.data();
        let course = self.course();
        let done = d.completed_lessons(course);
        let video_minutes_done = course
            .distinct_lessons()
            .iter()
            .filter(|slug| done.contains(*slug))
            .filter_map(|slug| course.lesson(slug))
            .map(|l| u64::from(l.minutes))
            .sum();
        Stats {
            modules: course
                .modules
                .iter()
                .map(|m| {
                    let (done, total) = d.module_done_count(course, &m.id);
                    ModuleStats {
                        id: m.id.clone(),
                        title: m.title.clone(),
                        done,
                        total,
                    }
                })
                .collect(),
            lessons_done: done.len(),
            lessons_total: course.distinct_lessons().len(),
            video_minutes_done,
            minutes_studied: d.seconds_studied() / 60,
            quiz_correct: d.quiz_correct(),
            quiz_answered: d.quiz_answered(),
            videos_opened: d.videos_opened(),
            xp_by_day: d
                .days
                .iter()
                .filter(|(_, s)| s.xp > 0)
                .map(|(k, s)| (*k, s.xp))
                .collect(),
            study_days: d.study_days().collect(),
        }
    }

    /// Calendar heatmap cells: whole weeks (Monday first) ending with `today`'s week.
    pub fn heatmap(&self, today: NaiveDate, weeks: u32) -> Vec<HeatCell> {
        let monday = today - Duration::days(i64::from(today.weekday().num_days_from_monday()));
        let start = monday - Duration::weeks(i64::from(weeks.max(1)) - 1);
        let mut out = Vec::new();
        let mut day = start;
        while day <= today {
            let s = self.data().days.get(&day);
            out.push(HeatCell {
                date: day,
                xp: s.map_or(0, |s| s.xp),
                studied: s.is_some_and(|s| s.studied),
            });
            day += Duration::days(1);
        }
        out
    }
}

impl fmt::Display for Summary {
    /// A text card for `qs-trainer progress`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const BAR: usize = 24;
        let filled = ((self.level.fraction() * BAR as f32).round() as usize).min(BAR);
        writeln!(f, "Level {} · {}", self.level.level, self.level.title)?;
        writeln!(
            f,
            "[{}{}] {} XP ({} to level {})",
            "█".repeat(filled),
            "░".repeat(BAR - filled),
            self.level.xp,
            self.level.xp_to_next(),
            self.level.level + 1
        )?;
        let flame = if self.streak > 0 { "🔥" } else { "🧊" };
        write!(
            f,
            "{flame} Streak: {} day{}",
            self.streak,
            if self.streak == 1 { "" } else { "s" }
        )?;
        write!(f, " (best {})", self.best_streak)?;
        if !self.studied_today && self.streak > 0 {
            write!(f, ". Study today to keep it going!")?;
        }
        writeln!(f)?;
        writeln!(
            f,
            "❄️  Freeze this week: {}",
            if self.freeze_available {
                "ready"
            } else {
                "used"
            }
        )?;
        writeln!(
            f,
            "📚 Lessons: {}/{} · Modules: {}/{}",
            self.lessons_done, self.lessons_total, self.modules_done, self.modules_total
        )?;
        writeln!(f, "🏅 Badges: {}/{}", self.badges.len(), self.badges_total)?;
        for b in &self.badges {
            writeln!(
                f,
                "   {} {}: {}",
                b.badge.icon, b.badge.name, b.badge.description
            )?;
        }
        Ok(())
    }
}
