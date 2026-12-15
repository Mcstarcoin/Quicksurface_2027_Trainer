//! Badges, defined as data in `badges.toml`.

use crate::course::CourseInfo;
use crate::data::ProgressData;
use crate::event::Event;
use crate::levels::level_for_xp;
use chrono::{DateTime, FixedOffset, Timelike};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const BUILTIN: &str = include_str!("../badges.toml");

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BadgeDef {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub rule: BadgeRule,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BadgeRule {
    LessonsCompleted {
        count: u32,
    },
    ModuleCompleted {
        module: String,
    },
    ModulesCompleted {
        count: u32,
    },
    AllLessons,
    Streak {
        days: u32,
    },
    QuizCorrect {
        count: u32,
    },
    Level {
        level: u32,
    },
    MinutesStudied {
        minutes: u32,
    },
    VideosOpened {
        count: u32,
    },
    DaysStudied {
        count: u32,
    },
    PerfectLessons {
        count: u32,
    },
    DailyGoals {
        count: u32,
    },
    /// Hours in local time; `to_hour` is excluded and the window may wrap past midnight.
    LessonCompletedBetween {
        from_hour: u32,
        to_hour: u32,
    },
}

#[derive(Deserialize)]
struct BadgeFile {
    badge: Vec<BadgeDef>,
}

/// Parse a badges file.
pub fn parse(text: &str) -> Result<Vec<BadgeDef>, toml::de::Error> {
    Ok(toml::from_str::<BadgeFile>(text)?.badge)
}

/// The badges shipped with the trainer.
pub fn builtin() -> Vec<BadgeDef> {
    parse(BUILTIN).expect("built-in badges.toml is valid (checked by tests)")
}

/// Problems with a badge list for this course (duplicate ids, unknown modules).
pub fn validate(badges: &[BadgeDef], course: &CourseInfo) -> Vec<String> {
    let mut problems = Vec::new();
    let mut seen = BTreeSet::new();
    for b in badges {
        if !seen.insert(b.id.as_str()) {
            problems.push(format!("duplicate badge id `{}`", b.id));
        }
        match &b.rule {
            BadgeRule::ModuleCompleted { module } if course.module(module).is_none() => {
                problems.push(format!("badge `{}` names unknown module `{module}`", b.id));
            }
            BadgeRule::LessonCompletedBetween { from_hour, to_hour }
                if *from_hour > 23 || *to_hour > 24 || from_hour == to_hour =>
            {
                problems.push(format!("badge `{}` has a bad hour window", b.id));
            }
            _ => {}
        }
    }
    problems
}

/// What a rule is checked against.
pub(crate) struct Ctx<'a> {
    pub data: &'a ProgressData,
    pub course: &'a CourseInfo,
    pub event: Option<(&'a Event, DateTime<FixedOffset>)>,
}

fn hour_in(hour: u32, from: u32, to: u32) -> bool {
    if from < to {
        hour >= from && hour < to
    } else {
        hour >= from || hour < to
    }
}

impl BadgeRule {
    pub(crate) fn earned(&self, cx: &Ctx) -> bool {
        let d = cx.data;
        match self {
            BadgeRule::LessonsCompleted { count } => {
                d.completed_lessons(cx.course).len() >= *count as usize
            }
            BadgeRule::ModuleCompleted { module } => d.modules_completed.contains_key(module),
            BadgeRule::ModulesCompleted { count } => d.modules_completed.len() >= *count as usize,
            BadgeRule::AllLessons => {
                let all = cx.course.distinct_lessons();
                !all.is_empty() && d.completed_lessons(cx.course).is_superset(&all)
            }
            BadgeRule::Streak { days } => d.streak.best >= *days,
            BadgeRule::QuizCorrect { count } => d.quiz_correct() >= *count as usize,
            BadgeRule::Level { level } => level_for_xp(d.total_xp(cx.course)) >= *level,
            BadgeRule::MinutesStudied { minutes } => {
                d.seconds_studied() >= u64::from(*minutes) * 60
            }
            BadgeRule::VideosOpened { count } => d.videos_opened() >= u64::from(*count),
            BadgeRule::DaysStudied { count } => d.study_days().count() >= *count as usize,
            BadgeRule::PerfectLessons { count } => d.perfect_lessons() >= *count as usize,
            BadgeRule::DailyGoals { count } => d.daily_goals_met() >= *count as usize,
            BadgeRule::LessonCompletedBetween { from_hour, to_hour } => match cx.event {
                Some((Event::LessonCompleted { .. }, at)) => {
                    hour_in(at.hour(), *from_hour, *to_hour)
                }
                _ => false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_parses_and_has_enough_badges() {
        let b = builtin();
        assert!(b.len() >= 10, "plan asks for 10+ badges, have {}", b.len());
        for id in [
            "first-import",
            "alignment-ace",
            "sketch-master",
            "cad-builder",
            "freeform-wizard",
            "workshop-hero",
            "academy-graduate",
            "night-owl",
            "streak-7",
            "completionist",
        ] {
            assert!(b.iter().any(|x| x.id == id), "missing {id}");
        }
    }

    #[test]
    fn hour_windows() {
        assert!(hour_in(23, 22, 4));
        assert!(hour_in(0, 22, 4));
        assert!(hour_in(3, 22, 4));
        assert!(!hour_in(4, 22, 4));
        assert!(!hour_in(21, 22, 4));
        assert!(hour_in(5, 5, 7));
        assert!(hour_in(6, 5, 7));
        assert!(!hour_in(7, 5, 7));
    }

    #[test]
    fn validate_flags_problems() {
        let course = CourseInfo::default();
        let mut b = parse(
            r#"
            [[badge]]
            id = "a"
            name = "A"
            description = ""
            icon = ""
            rule = { kind = "module_completed", module = "nope" }
            [[badge]]
            id = "a"
            name = "A"
            description = ""
            icon = ""
            rule = { kind = "all_lessons" }
            "#,
        )
        .unwrap();
        let p = validate(&b, &course);
        assert_eq!(p.len(), 2, "{p:?}");
        b.truncate(1);
        b[0].rule = BadgeRule::LessonCompletedBetween {
            from_hour: 5,
            to_hour: 5,
        };
        assert_eq!(validate(&b, &course).len(), 1);
    }
}
