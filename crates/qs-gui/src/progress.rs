//! Adapter from `qs-progress` to the window's [`ProgressEngine`].

use chrono::Local;
use qs_progress::{CourseInfo, ProgressData, ProgressStore, XpReason};

use crate::backend::{
    BadgeInfo, BadgeState, Event, LessonProgress, ProgressEngine, Reward, Summary,
};

/// Reward reasons the window gives a special toast and sound.
pub const REASON_PERFECT: &str = "Flawless lesson";
pub const REASON_DAILY_GOAL: &str = "Daily goal reached";

pub struct StoreEngine {
    store: ProgressStore,
}

impl StoreEngine {
    pub fn new(store: ProgressStore) -> Self {
        Self { store }
    }

    /// Open `progress.json` in `dir` for the given catalog.
    pub fn open_in(dir: &std::path::Path, catalog: &qs_catalog::Catalog) -> Result<Self, String> {
        ProgressStore::open_in(dir, CourseInfo::from_catalog(catalog))
            .map(Self::new)
            .map_err(|e| e.to_string())
    }

    /// A store that never touches the disk.
    pub fn in_memory(catalog: &qs_catalog::Catalog) -> Self {
        Self::new(ProgressStore::in_memory(CourseInfo::from_catalog(catalog)))
    }

    pub fn store(&self) -> &ProgressStore {
        &self.store
    }
}

fn to_store_event(e: Event) -> qs_progress::Event {
    use qs_progress::Event as E;
    let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
    match e {
        Event::StepChecked { lesson, step } => E::StepChecked {
            lesson,
            step: n(step),
        },
        Event::StepUnchecked { lesson, step } => E::StepUnchecked {
            lesson,
            step: n(step),
        },
        Event::LessonCompleted { lesson } => E::LessonCompleted { lesson },
        Event::QuizAnswered {
            lesson,
            question,
            correct,
        } => E::QuizAnswered {
            lesson,
            question: n(question),
            correct,
        },
        Event::SessionTick { seconds } => E::SessionTick { seconds },
        Event::VideoOpened { lesson } => E::VideoOpened { lesson },
        Event::PerfectLesson { lesson } => E::PerfectLesson { lesson },
    }
}

/// Map the engine's rewards to what the window celebrates.
pub fn to_rewards(rewards: Vec<qs_progress::Reward>) -> Vec<Reward> {
    use qs_progress::Reward as R;
    rewards
        .into_iter()
        .filter_map(|r| match r {
            R::XpGained { amount, reason } => Some(Reward::Xp {
                amount: i32::try_from(amount).unwrap_or(i32::MAX),
                reason: match reason {
                    XpReason::Step { .. } => "Step done",
                    XpReason::Lesson { .. } => "Lesson complete",
                    XpReason::Quiz { .. } => "Correct answer",
                    XpReason::Module { .. } => "Module finished",
                    XpReason::Perfect { .. } => REASON_PERFECT,
                    XpReason::DailyGoal { .. } => REASON_DAILY_GOAL,
                }
                .into(),
            }),
            R::LevelUp { level, title } => Some(Reward::LevelUp { level, title }),
            R::BadgeEarned {
                id,
                name,
                description,
                icon,
            } => Some(Reward::Badge(BadgeInfo {
                id,
                title: name,
                description,
                icon,
            })),
            R::StreakExtended { days, .. } => Some(Reward::Streak { days }),
            R::ModuleCompleted { title, .. } => Some(Reward::Note(format!("🏁 {title} finished!"))),
            R::StreakFreezeUsed { .. } => Some(Reward::Note(
                "🧊 Streak freeze used: your streak is safe".into(),
            )),
            R::StreakReset { previous } if previous > 1 => Some(Reward::Note(format!(
                "Streak reset after {previous} days. Start a new one today!"
            ))),
            R::StreakReset { .. } | R::LessonCompleted { .. } => None,
        })
        .collect()
}

impl ProgressEngine for StoreEngine {
    fn record(&mut self, event: Event) -> Vec<Reward> {
        // `record` only fails when saving fails; the window saves separately.
        let at = Local::now().fixed_offset();
        to_rewards(self.store.apply(&to_store_event(event), at))
    }

    fn summary(&self) -> Summary {
        let s = self.store.summary();
        let st = self.store.stats();
        let earned: std::collections::HashMap<&str, chrono::NaiveDate> = s
            .badges
            .iter()
            .map(|b| (b.badge.id.as_str(), b.earned_at.date_naive()))
            .collect();
        let badges = self
            .store
            .badges()
            .iter()
            .map(|b| BadgeState {
                earned_on: earned.get(b.id.as_str()).copied(),
                info: BadgeInfo {
                    id: b.id.clone(),
                    title: b.name.clone(),
                    description: b.description.clone(),
                    icon: b.icon.clone(),
                },
            })
            .collect();
        let sat = |v: u64| u32::try_from(v).unwrap_or(u32::MAX);
        Summary {
            xp: sat(s.level.xp),
            level: s.level.level,
            level_title: s.level.title.clone(),
            xp_into_level: sat(s.level.xp.saturating_sub(s.level.level_start_xp)),
            xp_for_next_level: sat(s.level.next_level_xp.saturating_sub(s.level.level_start_xp)),
            streak_days: s.streak,
            best_streak: s.best_streak,
            lessons_completed: s.lessons_done,
            minutes_in_app: sat(st.minutes_studied),
            videos_opened: sat(st.videos_opened),
            video_minutes_done: sat(st.video_minutes_done),
            badges,
            study_days: st.study_days.iter().copied().collect(),
            xp_by_day: st.xp_by_day.iter().map(|(d, x)| (*d, sat(*x))).collect(),
        }
    }

    fn lesson(&self, slug: &str) -> LessonProgress {
        self.store
            .lesson(slug)
            .map(|l| LessonProgress {
                steps_checked: l.checked.iter().map(|s| *s as usize).collect(),
                completed: l.completed_at.is_some(),
                quiz: l
                    .quiz
                    .iter()
                    .map(|(q, r)| (*q as usize, r.correct))
                    .collect(),
                quiz_attempts: l
                    .quiz
                    .iter()
                    .map(|(q, r)| (*q as usize, r.attempts))
                    .collect(),
                perfect: l.perfect,
            })
            .unwrap_or_default()
    }

    fn save(&mut self) -> Result<(), String> {
        self.store.save().map_err(|e| e.to_string())
    }

    fn export_json(&self) -> String {
        serde_json::to_string_pretty(self.store.data()).unwrap_or_default()
    }

    fn import_json(&mut self, json: &str) -> Result<Vec<Reward>, String> {
        let other: ProgressData = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let rewards = self.store.merge_at(&other, Local::now().fixed_offset());
        Ok(to_rewards(rewards))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> StoreEngine {
        StoreEngine::in_memory(&qs_catalog::Catalog::load_embedded().unwrap())
    }

    #[test]
    fn events_flow_through_to_rewards_and_summary() {
        let mut e = engine();
        let r = e.record(Event::StepChecked {
            lesson: "fit-surface".into(),
            step: 0,
        });
        assert!(r.contains(&Reward::Xp {
            amount: 10,
            reason: "Step done".into()
        }));
        e.record(Event::LessonCompleted {
            lesson: "fit-surface".into(),
        });
        let p = e.lesson("fit-surface");
        assert!(p.completed);
        assert!(p.steps_checked.contains(&0));
        let s = e.summary();
        assert_eq!(s.xp, 60);
        assert_eq!(s.lessons_completed, 1);
        assert!(s.badges.len() >= 10);
        assert!(s.xp_for_next_level > 0);
    }

    #[test]
    fn export_then_import_merges() {
        let mut a = engine();
        a.record(Event::LessonCompleted {
            lesson: "fit-surface".into(),
        });
        let mut b = engine();
        b.import_json(&a.export_json()).unwrap();
        assert!(b.lesson("fit-surface").completed);
        assert!(b.import_json("{oops").is_err());
    }
}
