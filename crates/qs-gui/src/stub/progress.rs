//! Stand-in for `qs-progress`, following the XP, level and badge rules in the
//! software plan closely enough for the window to celebrate real rewards.
//! It saves to `progress-preview.json` so it never clashes with the real
//! engine's `progress.json`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;

use chrono::{Duration as ChronoDuration, Local, NaiveDate, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};

use crate::backend::{
    BadgeInfo, BadgeState, Course, Event, LessonProgress, ProgressEngine, Reward, Summary,
};

pub const XP_STEP: u32 = 10;
pub const XP_LESSON: u32 = 50;
pub const XP_QUIZ: u32 = 20;
pub const XP_MODULE: u32 = 200;

/// XP needed to go from level `n` to `n + 1`: 100 × n^1.5, rounded.
pub fn xp_to_next(level: u32) -> u32 {
    (100.0 * (level as f64).powf(1.5)).round() as u32
}

/// (level, xp into that level, xp needed for the next one)
pub fn level_for(xp: u32) -> (u32, u32, u32) {
    let mut level = 1;
    let mut rest = xp;
    loop {
        let need = xp_to_next(level);
        if rest < need {
            return (level, rest, need);
        }
        rest -= need;
        level += 1;
    }
}

pub fn level_title(level: u32) -> &'static str {
    match level {
        0..=2 => "Point Cloud Rookie",
        3..=5 => "Mesh Wrangler",
        6..=9 => "Sketch Artist",
        10..=14 => "Surface Sculptor",
        _ => "Reverse Engineering Legend",
    }
}

fn badge_defs() -> Vec<BadgeInfo> {
    let b = |id: &str, icon: &str, title: &str, description: &str| BadgeInfo {
        id: id.into(),
        title: title.into(),
        description: description.into(),
        icon: icon.into(),
    };
    vec![
        b("first-step", "👣", "First Step", "Tick your first step."),
        b(
            "first-import",
            "📥",
            "First Import",
            "Finish your first lesson.",
        ),
        b(
            "quiz-whiz",
            "❓",
            "Quiz Whiz",
            "Answer 5 quiz questions correctly.",
        ),
        b(
            "alignment-ace",
            "🎯",
            "Alignment Ace",
            "Finish the Alignment module.",
        ),
        b(
            "sketch-master",
            "✏",
            "Sketch Master",
            "Finish the 2D sketch module.",
        ),
        b(
            "cad-builder",
            "🔧",
            "CAD Builder",
            "Finish the CAD features module.",
        ),
        b(
            "freeform-wizard",
            "🌀",
            "Freeform Wizard",
            "Finish the Free form module.",
        ),
        b(
            "workshop-hero",
            "🏆",
            "Workshop Hero",
            "Finish a workshop lesson.",
        ),
        b(
            "academy-graduate",
            "🎓",
            "Academy Graduate",
            "Finish every Academy project.",
        ),
        b(
            "night-owl",
            "🌙",
            "Night Owl",
            "Finish a lesson between 22:00 and 04:00.",
        ),
        b("streak-7", "🔥", "7-Day Streak", "Study 7 days in a row."),
        b(
            "completionist",
            "💯",
            "Completionist",
            "Finish all 146 lessons.",
        ),
    ]
}

fn module_badge(module: &str) -> Option<&'static str> {
    match module {
        "alignment" => Some("alignment-ace"),
        "sketch-2d" => Some("sketch-master"),
        "cad-features" => Some("cad-builder"),
        "freeform" => Some("freeform-wizard"),
        "academy" => Some("academy-graduate"),
        _ => None,
    }
}

#[derive(Default, Serialize, Deserialize, Clone)]
struct LessonRecord {
    steps: BTreeSet<usize>,
    completed: bool,
    quiz: BTreeMap<usize, bool>,
}

#[derive(Default, Serialize, Deserialize, Clone)]
struct State {
    schema: u32,
    xp: u32,
    lessons: BTreeMap<String, LessonRecord>,
    xp_by_day: BTreeMap<NaiveDate, u32>,
    study_days: BTreeSet<NaiveDate>,
    badges: BTreeMap<String, NaiveDate>,
    seconds_in_app: u64,
    videos_opened: u32,
    best_streak: u32,
    modules_done: BTreeSet<String>,
}

pub struct StubProgress {
    state: State,
    path: Option<PathBuf>,
    lesson_module: HashMap<String, String>,
    module_sizes: HashMap<String, usize>,
    total_lessons: usize,
    clock: Box<dyn Fn() -> NaiveDateTime>,
}

impl StubProgress {
    /// `path`: where to persist; `None` keeps everything in memory.
    pub fn open(course: &Course, path: Option<PathBuf>) -> Self {
        let state = path
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let mut module_sizes = HashMap::new();
        for l in &course.lessons {
            *module_sizes.entry(l.module.clone()).or_insert(0) += 1;
        }
        Self {
            state,
            path,
            lesson_module: course
                .lessons
                .iter()
                .map(|l| (l.slug.clone(), l.module.clone()))
                .collect(),
            module_sizes,
            total_lessons: course.lessons.len(),
            clock: Box::new(|| Local::now().naive_local()),
        }
    }

    pub fn with_clock(mut self, clock: impl Fn() -> NaiveDateTime + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }

    fn today(&self) -> NaiveDate {
        (self.clock)().date()
    }

    fn streak(&self) -> u32 {
        let today = self.today();
        let mut day = if self.state.study_days.contains(&today) {
            today
        } else {
            today - ChronoDuration::days(1)
        };
        let mut n = 0;
        while self.state.study_days.contains(&day) {
            n += 1;
            day -= ChronoDuration::days(1);
        }
        n
    }

    fn add_xp(&mut self, amount: u32, reason: &str, out: &mut Vec<Reward>) {
        let today = self.today();
        self.state.xp += amount;
        *self.state.xp_by_day.entry(today).or_insert(0) += amount;
        out.push(Reward::Xp {
            amount: amount as i32,
            reason: reason.into(),
        });
    }

    fn remove_xp(&mut self, amount: u32, reason: &str, out: &mut Vec<Reward>) {
        let today = self.today();
        let taken = amount.min(self.state.xp);
        self.state.xp -= taken;
        if let Some(d) = self.state.xp_by_day.get_mut(&today) {
            *d = d.saturating_sub(taken);
        }
        out.push(Reward::Xp {
            amount: -(taken as i32),
            reason: reason.into(),
        });
    }

    fn award(&mut self, id: &str, out: &mut Vec<Reward>) {
        if self.state.badges.contains_key(id) {
            return;
        }
        if let Some(info) = badge_defs().into_iter().find(|b| b.id == id) {
            self.state.badges.insert(id.into(), self.today());
            out.push(Reward::Badge(info));
        }
    }

    fn mark_study_day(&mut self, out: &mut Vec<Reward>) {
        let today = self.today();
        if self.state.study_days.insert(today) {
            let s = self.streak();
            self.state.best_streak = self.state.best_streak.max(s);
            out.push(Reward::Streak { days: s });
            if s >= 7 {
                self.award("streak-7", out);
            }
        }
    }

    fn completed_count(&self) -> usize {
        self.state.lessons.values().filter(|l| l.completed).count()
    }
}

impl ProgressEngine for StubProgress {
    fn record(&mut self, event: Event) -> Vec<Reward> {
        let level_before = level_for(self.state.xp).0;
        let mut out = Vec::new();
        match event {
            Event::StepChecked { lesson, step } => {
                let rec = self.state.lessons.entry(lesson).or_default();
                if rec.steps.insert(step) {
                    self.add_xp(XP_STEP, "Step done", &mut out);
                    self.mark_study_day(&mut out);
                    self.award("first-step", &mut out);
                }
            }
            Event::StepUnchecked { lesson, step } => {
                let rec = self.state.lessons.entry(lesson).or_default();
                if rec.steps.remove(&step) {
                    self.remove_xp(XP_STEP, "Step unticked", &mut out);
                }
            }
            Event::LessonCompleted { lesson } => {
                let rec = self.state.lessons.entry(lesson.clone()).or_default();
                if !rec.completed {
                    rec.completed = true;
                    self.add_xp(XP_LESSON, "Lesson complete", &mut out);
                    self.mark_study_day(&mut out);
                    self.award("first-import", &mut out);
                    let hour = (self.clock)().hour();
                    if !(4..22).contains(&hour) {
                        self.award("night-owl", &mut out);
                    }
                    if let Some(module) = self.lesson_module.get(&lesson).cloned() {
                        if module == "workshops" {
                            self.award("workshop-hero", &mut out);
                        }
                        let done = self
                            .state
                            .lessons
                            .iter()
                            .filter(|(slug, r)| {
                                r.completed && self.lesson_module.get(*slug) == Some(&module)
                            })
                            .count();
                        if Some(&done) == self.module_sizes.get(&module)
                            && self.state.modules_done.insert(module.clone())
                        {
                            self.add_xp(XP_MODULE, "Module finished", &mut out);
                            if let Some(b) = module_badge(&module) {
                                self.award(b, &mut out);
                            }
                        }
                    }
                    if self.completed_count() >= self.total_lessons {
                        self.award("completionist", &mut out);
                    }
                }
            }
            Event::QuizAnswered {
                lesson,
                question,
                correct,
            } => {
                let rec = self.state.lessons.entry(lesson).or_default();
                if let std::collections::btree_map::Entry::Vacant(e) = rec.quiz.entry(question) {
                    e.insert(correct);
                    if correct {
                        self.add_xp(XP_QUIZ, "Correct answer", &mut out);
                    }
                    self.mark_study_day(&mut out);
                    let right = self
                        .state
                        .lessons
                        .values()
                        .flat_map(|l| l.quiz.values())
                        .filter(|c| **c)
                        .count();
                    if right >= 5 {
                        self.award("quiz-whiz", &mut out);
                    }
                }
            }
            Event::SessionTick { seconds } => {
                self.state.seconds_in_app += u64::from(seconds);
            }
            Event::VideoOpened { .. } => {
                self.state.videos_opened += 1;
            }
        }
        let level_after = level_for(self.state.xp).0;
        if level_after > level_before {
            out.push(Reward::LevelUp {
                level: level_after,
                title: level_title(level_after).into(),
            });
        }
        out
    }

    fn summary(&self) -> Summary {
        let (level, into, need) = level_for(self.state.xp);
        let badges = badge_defs()
            .into_iter()
            .map(|info| BadgeState {
                earned_on: self.state.badges.get(&info.id).copied(),
                info,
            })
            .collect();
        Summary {
            xp: self.state.xp,
            level,
            level_title: level_title(level).into(),
            xp_into_level: into,
            xp_for_next_level: need,
            streak_days: self.streak(),
            best_streak: self.state.best_streak,
            lessons_completed: self.completed_count(),
            minutes_in_app: (self.state.seconds_in_app / 60) as u32,
            videos_opened: self.state.videos_opened,
            badges,
            study_days: self.state.study_days.clone(),
            xp_by_day: self.state.xp_by_day.clone(),
        }
    }

    fn lesson(&self, slug: &str) -> LessonProgress {
        self.state
            .lessons
            .get(slug)
            .map(|r| LessonProgress {
                steps_checked: r.steps.clone(),
                completed: r.completed,
                quiz: r.quiz.clone(),
            })
            .unwrap_or_default()
    }

    fn save(&mut self) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, self.export_json()).map_err(|e| e.to_string())?;
        fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    fn export_json(&self) -> String {
        let mut s = self.state.clone();
        s.schema = 1;
        serde_json::to_string_pretty(&s).unwrap_or_default()
    }

    fn import_json(&mut self, json: &str) -> Result<(), String> {
        let other: State = serde_json::from_str(json).map_err(|e| e.to_string())?;
        // Merge: keep the union of everything, the larger of the counters.
        for (slug, rec) in other.lessons {
            let mine = self.state.lessons.entry(slug).or_default();
            mine.steps.extend(rec.steps);
            mine.completed |= rec.completed;
            for (q, c) in rec.quiz {
                mine.quiz.entry(q).or_insert(c);
            }
        }
        for (day, xp) in other.xp_by_day {
            let e = self.state.xp_by_day.entry(day).or_insert(0);
            *e = (*e).max(xp);
        }
        self.state.xp = self.state.xp.max(other.xp);
        self.state.study_days.extend(other.study_days);
        for (b, d) in other.badges {
            self.state.badges.entry(b).or_insert(d);
        }
        self.state.seconds_in_app = self.state.seconds_in_app.max(other.seconds_in_app);
        self.state.videos_opened = self.state.videos_opened.max(other.videos_opened);
        self.state.best_streak = self.state.best_streak.max(other.best_streak);
        self.state.modules_done.extend(other.modules_done);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stub::catalog::load_course;
    use std::cell::Cell;
    use std::rc::Rc;

    fn at(y: i32, m: u32, d: u32, h: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(h, 0, 0)
            .unwrap()
    }

    #[test]
    fn level_curve() {
        assert_eq!(level_for(0), (1, 0, 100));
        assert_eq!(level_for(99).0, 1);
        assert_eq!(level_for(100), (2, 0, 283));
        assert_eq!(level_for(383).0, 3);
        assert_eq!(level_title(1), "Point Cloud Rookie");
        assert_eq!(level_title(20), "Reverse Engineering Legend");
    }

    #[test]
    fn steps_lessons_and_quiz_give_xp_once() {
        let c = load_course();
        let mut p = StubProgress::open(&c, None).with_clock(|| at(2026, 12, 15, 12));
        let r = p.record(Event::StepChecked {
            lesson: "fit-surface".into(),
            step: 0,
        });
        assert!(r
            .iter()
            .any(|x| matches!(x, Reward::Badge(b) if b.id == "first-step")));
        assert!(p
            .record(Event::StepChecked {
                lesson: "fit-surface".into(),
                step: 0
            })
            .is_empty());
        assert_eq!(p.summary().xp, XP_STEP);
        p.record(Event::StepUnchecked {
            lesson: "fit-surface".into(),
            step: 0,
        });
        assert_eq!(p.summary().xp, 0);

        let r = p.record(Event::LessonCompleted {
            lesson: "fit-surface".into(),
        });
        assert!(r
            .iter()
            .any(|x| matches!(x, Reward::Badge(b) if b.id == "first-import")));
        assert!(!r
            .iter()
            .any(|x| matches!(x, Reward::Badge(b) if b.id == "night-owl")));
        p.record(Event::QuizAnswered {
            lesson: "fit-surface".into(),
            question: 0,
            correct: true,
        });
        p.record(Event::QuizAnswered {
            lesson: "fit-surface".into(),
            question: 0,
            correct: true,
        });
        assert_eq!(p.summary().xp, XP_LESSON + XP_QUIZ);
        assert!(p.lesson("fit-surface").completed);
    }

    #[test]
    fn finishing_a_module_gives_bonus_badge_and_level_up() {
        let c = load_course();
        let mut p = StubProgress::open(&c, None).with_clock(|| at(2026, 12, 15, 23));
        let mut rewards = Vec::new();
        for l in c.lessons_in("alignment") {
            rewards.extend(p.record(Event::LessonCompleted {
                lesson: l.slug.clone(),
            }));
        }
        let ids: Vec<_> = rewards
            .iter()
            .filter_map(|r| match r {
                Reward::Badge(b) => Some(b.id.as_str()),
                _ => None,
            })
            .collect();
        assert!(ids.contains(&"alignment-ace"));
        assert!(ids.contains(&"night-owl"));
        assert!(rewards.iter().any(|r| matches!(r, Reward::LevelUp { .. })));
        assert_eq!(p.summary().xp, 5 * XP_LESSON + XP_MODULE);
    }

    #[test]
    fn streak_counts_consecutive_days() {
        let c = load_course();
        let day = Rc::new(Cell::new(1u32));
        let d2 = day.clone();
        let mut p = StubProgress::open(&c, None).with_clock(move || at(2026, 12, d2.get(), 10));
        for d in 1..=7 {
            day.set(d);
            p.record(Event::StepChecked {
                lesson: "x".into(),
                step: d as usize,
            });
        }
        let s = p.summary();
        assert_eq!(s.streak_days, 7);
        assert!(s
            .badges
            .iter()
            .any(|b| b.info.id == "streak-7" && b.earned_on.is_some()));
        day.set(8);
        assert_eq!(p.summary().streak_days, 7, "yesterday still counts");
        day.set(10);
        assert_eq!(p.summary().streak_days, 0);
    }

    #[test]
    fn save_export_import_round_trip() {
        let c = load_course();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.json");
        let mut p = StubProgress::open(&c, Some(path.clone()));
        p.record(Event::LessonCompleted {
            lesson: "fit-surface".into(),
        });
        p.save().unwrap();
        let reopened = StubProgress::open(&c, Some(path));
        assert!(reopened.lesson("fit-surface").completed);

        let mut fresh = StubProgress::open(&c, None);
        fresh.import_json(&p.export_json()).unwrap();
        assert!(fresh.lesson("fit-surface").completed);
        assert!(fresh.import_json("not json").is_err());
    }
}
