//! # qs-progress
//!
//! The progress tracker for the QuickSurface trainer. It turns learning
//! events (a step ticked, a lesson finished, a quiz answered) into rewards
//! the window can celebrate: XP, level-ups, streak changes and badges.
//!
//! ```
//! use qs_progress::{CourseInfo, Event, ProgressStore, Reward};
//!
//! let mut store = ProgressStore::in_memory(CourseInfo::default());
//! let rewards = store.record(Event::StepChecked { lesson: "fit-surface".into(), step: 0 }).unwrap();
//! assert!(rewards.iter().any(|r| matches!(r, Reward::XpGained { amount: 10, .. })));
//! println!("{}", store.summary());
//! ```
//!
//! ## Rules
//!
//! * XP: 10 per step ticked (first time only), 50 per lesson, 20 per correct
//!   quiz answer (first time only), 200 per module finished.
//! * Levels: going from level `n` to `n + 1` takes `round(100 × n^1.5)` XP.
//! * Streak: local calendar days; one free freeze per ISO week covers a missed day.
//! * Badges: data in `badges.toml`.
//! * Progress lives in `progress.json` (schema-versioned, written atomically).

pub mod badges;
pub mod course;
pub mod data;
pub mod event;
pub mod levels;
pub mod stats;
pub mod store;
pub mod streak;

pub use badges::{BadgeDef, BadgeRule};
pub use course::{CourseInfo, LessonInfo, ModuleInfo};
pub use data::{ProgressData, SCHEMA_VERSION};
pub use event::{Event, Reward, XpReason};
pub use levels::LevelInfo;
pub use stats::{Stats, Summary};
pub use store::{default_data_dir, ProgressError, ProgressStore};
pub use streak::Streak;
