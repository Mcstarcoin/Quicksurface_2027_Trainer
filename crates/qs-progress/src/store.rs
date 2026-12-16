//! The progress store: applies events, hands back rewards, saves to disk.

use crate::badges::{self, BadgeDef, Ctx};
use crate::course::CourseInfo;
use crate::data::{LessonProgress, ProgressData};
use crate::event::{
    Event, Reward, XpReason, DAILY_GOAL_XP, STUDY_DAY_SECONDS, XP_DAILY_GOAL, XP_LESSON, XP_MODULE,
    XP_PERFECT, XP_QUIZ, XP_STEP,
};
use crate::levels::{level_for_xp, title_for_level};
use crate::streak::StreakOutcome;
use chrono::{DateTime, FixedOffset, Local};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "progress.json";

#[derive(Debug, thiserror::Error)]
pub enum ProgressError {
    #[error("could not find a data folder for this user")]
    NoDataDir,
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{path} is not a valid progress file: {source}")]
    Corrupt {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("{path} was written by a newer trainer (schema {found}); please update the app")]
    TooNew { path: PathBuf, found: u32 },
}

pub type Result<T> = std::result::Result<T, ProgressError>;

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> ProgressError + '_ {
    move |source| ProgressError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// The app's data folder, from the OS (e.g. `%APPDATA%\qs-trainer\data` on Windows).
pub fn default_data_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "qs-trainer").map(|d| d.data_dir().to_path_buf())
}

pub struct ProgressStore {
    path: Option<PathBuf>,
    data: ProgressData,
    course: CourseInfo,
    badges: Vec<BadgeDef>,
}

impl ProgressStore {
    /// Open `progress.json` in the default data folder.
    pub fn open(course: CourseInfo) -> Result<Self> {
        let dir = default_data_dir().ok_or(ProgressError::NoDataDir)?;
        Self::open_in(&dir, course)
    }

    /// Open (or start) `progress.json` in `dir`.
    pub fn open_in(dir: &Path, course: CourseInfo) -> Result<Self> {
        let path = dir.join(FILE_NAME);
        let mut data = if path.exists() {
            load(&path)?
        } else {
            ProgressData::default()
        };
        data.carry_over_renamed(&course);
        Ok(Self {
            path: Some(path),
            data,
            course,
            badges: badges::builtin(),
        })
    }

    /// A store that never touches the disk (for tests and previews).
    pub fn in_memory(course: CourseInfo) -> Self {
        Self {
            path: None,
            data: ProgressData::default(),
            course,
            badges: badges::builtin(),
        }
    }

    /// Use a different badge list.
    pub fn with_badges(mut self, badges: Vec<BadgeDef>) -> Self {
        self.badges = badges;
        self
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
    pub fn data(&self) -> &ProgressData {
        &self.data
    }
    pub fn course(&self) -> &CourseInfo {
        &self.course
    }
    pub fn badges(&self) -> &[BadgeDef] {
        &self.badges
    }
    pub fn lesson(&self, slug: &str) -> Option<&LessonProgress> {
        self.data.lessons.get(slug)
    }
    pub fn total_xp(&self) -> u64 {
        self.data.total_xp(&self.course)
    }

    /// Record an event now, save, and return what to celebrate.
    pub fn record(&mut self, event: Event) -> Result<Vec<Reward>> {
        self.record_at(event, Local::now().fixed_offset())
    }

    /// Record an event at a given local time, save, and return the rewards.
    pub fn record_at(&mut self, event: Event, at: DateTime<FixedOffset>) -> Result<Vec<Reward>> {
        let rewards = self.apply(&event, at);
        self.save()?;
        Ok(rewards)
    }

    /// Apply an event without saving.
    pub fn apply(&mut self, event: &Event, at: DateTime<FixedOffset>) -> Vec<Reward> {
        let level_before = level_for_xp(self.total_xp());
        let day = at.date_naive();
        let mut rewards = Vec::new();
        let mut gained = 0;
        let mut counts_as_study = true;

        match event {
            Event::StepChecked { lesson, step } => {
                let lp = self.data.lessons.entry(lesson.clone()).or_default();
                lp.checked.insert(*step);
                if lp.rewarded_steps.insert(*step) {
                    gained += XP_STEP;
                    rewards.push(Reward::XpGained {
                        amount: XP_STEP,
                        reason: XpReason::Step {
                            lesson: lesson.clone(),
                            step: *step,
                        },
                    });
                }
            }
            Event::StepUnchecked { lesson, step } => {
                if let Some(lp) = self.data.lessons.get_mut(lesson) {
                    lp.checked.remove(step);
                }
                counts_as_study = false;
            }
            Event::LessonCompleted { lesson } => {
                gained += self.complete_lesson(lesson, at, &mut rewards);
            }
            Event::QuizAnswered {
                lesson,
                question,
                correct,
            } => {
                let rec = self
                    .data
                    .lessons
                    .entry(lesson.clone())
                    .or_default()
                    .quiz
                    .entry(*question)
                    .or_default();
                rec.attempts += 1;
                if *correct && !rec.correct {
                    rec.correct = true;
                    gained += XP_QUIZ;
                    rewards.push(Reward::XpGained {
                        amount: XP_QUIZ,
                        reason: XpReason::Quiz {
                            lesson: lesson.clone(),
                            question: *question,
                        },
                    });
                }
            }
            Event::SessionTick { seconds } => {
                let ds = self.data.days.entry(day).or_default();
                ds.seconds += u64::from(*seconds);
                counts_as_study = ds.seconds >= STUDY_DAY_SECONDS;
            }
            Event::VideoOpened { lesson } => {
                self.data
                    .lessons
                    .entry(lesson.clone())
                    .or_default()
                    .video_opens += 1;
            }
            Event::PerfectLesson { lesson } => {
                if let Some(lp) = self.data.lessons.get_mut(lesson) {
                    if lp.completed_at.is_some() && !lp.perfect {
                        lp.perfect = true;
                        gained += XP_PERFECT;
                        rewards.push(Reward::XpGained {
                            amount: XP_PERFECT,
                            reason: XpReason::Perfect {
                                lesson: lesson.clone(),
                            },
                        });
                    }
                }
            }
        }

        let ds = self.data.days.entry(day).or_default();
        ds.xp += gained;
        if !ds.goal_met && ds.xp >= DAILY_GOAL_XP {
            ds.goal_met = true;
            ds.xp += XP_DAILY_GOAL;
            rewards.push(Reward::XpGained {
                amount: XP_DAILY_GOAL,
                reason: XpReason::DailyGoal { day },
            });
        }
        if !matches!(event, Event::SessionTick { .. }) {
            ds.events += 1;
        }
        if counts_as_study {
            ds.studied = true;
            match self.data.streak.register_day(day) {
                StreakOutcome::Unchanged => {}
                StreakOutcome::Started => rewards.push(Reward::StreakExtended {
                    days: 1,
                    best: self.data.streak.best,
                }),
                StreakOutcome::Extended { freezes } => {
                    rewards.extend(
                        freezes
                            .into_iter()
                            .map(|day| Reward::StreakFreezeUsed { day }),
                    );
                    rewards.push(Reward::StreakExtended {
                        days: self.data.streak.current,
                        best: self.data.streak.best,
                    });
                }
                StreakOutcome::Reset { previous } => {
                    rewards.push(Reward::StreakReset { previous });
                    rewards.push(Reward::StreakExtended {
                        days: 1,
                        best: self.data.streak.best,
                    });
                }
            }
        }

        self.push_level_and_badges(level_before, Some((event, at)), at, &mut rewards);
        rewards
    }

    /// Mark a lesson (and any lesson sharing its video) done; returns XP gained.
    fn complete_lesson(
        &mut self,
        lesson: &str,
        at: DateTime<FixedOffset>,
        rewards: &mut Vec<Reward>,
    ) -> u64 {
        let twins = self.course.twins(lesson);
        let already = twins.iter().any(|s| self.data.is_completed(s));
        for s in &twins {
            let lp = self.data.lessons.entry(s.clone()).or_default();
            lp.completed_at.get_or_insert(at);
        }
        if already {
            return 0;
        }
        let mut gained = XP_LESSON;
        rewards.push(Reward::LessonCompleted {
            lesson: lesson.to_string(),
        });
        rewards.push(Reward::XpGained {
            amount: XP_LESSON,
            reason: XpReason::Lesson {
                lesson: lesson.to_string(),
            },
        });

        let mut modules: Vec<(String, String)> = Vec::new();
        for s in &twins {
            for m in self.course.modules_of(s) {
                if !modules.iter().any(|(id, _)| id == &m.id) {
                    modules.push((m.id.clone(), m.title.clone()));
                }
            }
        }
        for (id, title) in modules {
            if !self.data.modules_completed.contains_key(&id)
                && self.data.module_is_complete(&self.course, &id)
            {
                self.data.modules_completed.insert(id.clone(), at);
                gained += XP_MODULE;
                rewards.push(Reward::ModuleCompleted {
                    module: id.clone(),
                    title,
                });
                rewards.push(Reward::XpGained {
                    amount: XP_MODULE,
                    reason: XpReason::Module { module: id },
                });
            }
        }
        gained
    }

    fn push_level_and_badges(
        &mut self,
        level_before: u32,
        event: Option<(&Event, DateTime<FixedOffset>)>,
        at: DateTime<FixedOffset>,
        rewards: &mut Vec<Reward>,
    ) {
        let level_after = level_for_xp(self.total_xp());
        if level_after > level_before {
            rewards.push(Reward::LevelUp {
                level: level_after,
                title: title_for_level(level_after).to_string(),
            });
        }
        let cx = Ctx {
            data: &self.data,
            course: &self.course,
            event,
        };
        let new: Vec<&BadgeDef> = self
            .badges
            .iter()
            .filter(|b| !self.data.badges.contains_key(&b.id) && b.rule.earned(&cx))
            .collect();
        for b in new {
            rewards.push(Reward::BadgeEarned {
                id: b.id.clone(),
                name: b.name.clone(),
                description: b.description.clone(),
                icon: b.icon.clone(),
            });
            self.data.badges.insert(b.id.clone(), at);
        }
    }

    /// Write `progress.json` atomically (temp file, flush, rename).
    pub fn save(&self) -> Result<()> {
        match &self.path {
            Some(p) => write_atomic(p, &self.data),
            None => Ok(()),
        }
    }

    /// Copy the progress to a file of the learner's choice.
    pub fn export_to(&self, path: &Path) -> Result<()> {
        write_atomic(path, &self.data)
    }

    /// Merge a progress file exported from another computer, save, and return
    /// any rewards the combined progress now earns.
    pub fn import_from(&mut self, path: &Path) -> Result<Vec<Reward>> {
        let other = load(path)?;
        let rewards = self.merge_at(&other, Local::now().fixed_offset());
        self.save()?;
        Ok(rewards)
    }

    /// Merge without saving.
    pub fn merge_at(&mut self, other: &ProgressData, at: DateTime<FixedOffset>) -> Vec<Reward> {
        let level_before = level_for_xp(self.total_xp());
        self.data.merge(other);
        let mut rewards = Vec::new();
        let module_ids: Vec<(String, String)> = self
            .course
            .modules
            .iter()
            .map(|m| (m.id.clone(), m.title.clone()))
            .collect();
        for (id, title) in module_ids {
            if !self.data.modules_completed.contains_key(&id)
                && self.data.module_is_complete(&self.course, &id)
            {
                self.data.modules_completed.insert(id.clone(), at);
                rewards.push(Reward::ModuleCompleted { module: id, title });
            }
        }
        self.push_level_and_badges(level_before, None, at, &mut rewards);
        rewards
    }
}

fn load(path: &Path) -> Result<ProgressData> {
    let text = fs::read_to_string(path).map_err(io_err(path))?;
    let mut data: ProgressData =
        serde_json::from_str(&text).map_err(|source| ProgressError::Corrupt {
            path: path.to_path_buf(),
            source,
        })?;
    data.migrate().map_err(|found| ProgressError::TooNew {
        path: path.to_path_buf(),
        found,
    })?;
    Ok(data)
}

fn write_atomic(path: &Path, data: &ProgressData) -> Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir).map_err(io_err(dir))?;
    }
    let json = serde_json::to_string_pretty(data).expect("progress data always serialises");
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    {
        let mut f = fs::File::create(&tmp).map_err(io_err(&tmp))?;
        f.write_all(json.as_bytes()).map_err(io_err(&tmp))?;
        f.sync_all().map_err(io_err(&tmp))?;
    }
    fs::rename(&tmp, path).map_err(io_err(path))
}
