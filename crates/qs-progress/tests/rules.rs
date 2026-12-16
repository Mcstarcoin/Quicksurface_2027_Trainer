use chrono::{DateTime, FixedOffset, NaiveDate, TimeZone};
use qs_progress::event::{XP_DAILY_GOAL, XP_LESSON, XP_MODULE, XP_PERFECT, XP_QUIZ, XP_STEP};
use qs_progress::*;

fn course() -> CourseInfo {
    let l = |s: &str, m: u32| LessonInfo {
        slug: s.into(),
        minutes: m,
    };
    CourseInfo {
        modules: vec![
            ModuleInfo {
                id: "quickstart".into(),
                title: "Quickstart".into(),
                lessons: vec![l("qs-1", 5), l("qs-2", 7)],
            },
            ModuleInfo {
                id: "alignment".into(),
                title: "Aligning objects in space".into(),
                lessons: vec![l("align-1", 6)],
            },
            ModuleInfo {
                id: "freeform".into(),
                title: "Free form modelling".into(),
                lessons: vec![l("shell-a", 8), l("ff-2", 4)],
            },
            ModuleInfo {
                id: "tips".into(),
                title: "Tips and tricks".into(),
                lessons: vec![l("shell-b", 8)],
            },
        ],
        shared_video: vec![vec!["shell-a".into(), "shell-b".into()]],
        renamed: Default::default(),
    }
}

fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32, offset_hours: i32) -> DateTime<FixedOffset> {
    FixedOffset::east_opt(offset_hours * 3600)
        .unwrap()
        .with_ymd_and_hms(y, mo, d, h, mi, 0)
        .unwrap()
}

fn noon(d: u32) -> DateTime<FixedOffset> {
    at(2026, 12, d, 12, 0, 0)
}

fn step(lesson: &str, step: u32) -> Event {
    Event::StepChecked {
        lesson: lesson.into(),
        step,
    }
}
fn done(lesson: &str) -> Event {
    Event::LessonCompleted {
        lesson: lesson.into(),
    }
}

fn xp(r: &[Reward]) -> u64 {
    r.iter()
        .map(|x| {
            if let Reward::XpGained { amount, .. } = x {
                *amount
            } else {
                0
            }
        })
        .sum()
}
fn has_badge(r: &[Reward], id: &str) -> bool {
    r.iter()
        .any(|x| matches!(x, Reward::BadgeEarned { id: b, .. } if b == id))
}

#[test]
fn step_xp_once_and_uncheck_keeps_xp() {
    let mut s = ProgressStore::in_memory(course());
    assert_eq!(xp(&s.apply(&step("qs-1", 0), noon(14))), XP_STEP);
    s.apply(
        &Event::StepUnchecked {
            lesson: "qs-1".into(),
            step: 0,
        },
        noon(14),
    );
    assert!(s.lesson("qs-1").unwrap().checked.is_empty());
    assert_eq!(
        xp(&s.apply(&step("qs-1", 0), noon(14))),
        0,
        "re-ticking gives no XP"
    );
    assert_eq!(s.total_xp(), XP_STEP);
}

#[test]
fn quiz_xp_only_for_first_correct_answer() {
    let mut s = ProgressStore::in_memory(course());
    let q = |c| Event::QuizAnswered {
        lesson: "qs-1".into(),
        question: 0,
        correct: c,
    };
    assert_eq!(xp(&s.apply(&q(false), noon(14))), 0);
    assert_eq!(xp(&s.apply(&q(true), noon(14))), XP_QUIZ);
    assert_eq!(xp(&s.apply(&q(true), noon(14))), 0);
    assert_eq!(s.lesson("qs-1").unwrap().quiz[&0].attempts, 3);
}

#[test]
fn lesson_and_module_completion() {
    let mut s = ProgressStore::in_memory(course());
    let r = s.apply(&done("qs-1"), noon(14));
    assert_eq!(xp(&r), XP_LESSON);
    assert!(has_badge(&r, "first-import"));
    assert_eq!(
        xp(&s.apply(&done("qs-1"), noon(14))),
        0,
        "completing twice gives nothing"
    );

    let r = s.apply(&done("qs-2"), noon(14));
    // The module bonus also crosses the daily goal.
    assert_eq!(xp(&r), XP_LESSON + XP_MODULE + XP_DAILY_GOAL);
    assert!(r
        .iter()
        .any(|x| matches!(x, Reward::ModuleCompleted { module, .. } if module == "quickstart")));
    assert!(has_badge(&r, "quick-starter"));

    let r = s.apply(&done("align-1"), noon(14));
    assert!(has_badge(&r, "alignment-ace"));
    assert_eq!(s.total_xp(), 3 * XP_LESSON + 2 * XP_MODULE + XP_DAILY_GOAL);
}

#[test]
fn shared_video_counts_once_and_completes_both_modules() {
    let mut s = ProgressStore::in_memory(course());
    s.apply(&done("ff-2"), noon(14));
    let r = s.apply(&done("shell-b"), noon(14));
    // shell-b finishes Tips; its twin shell-a finishes Free form modelling.
    assert_eq!(xp(&r), XP_LESSON + 2 * XP_MODULE + XP_DAILY_GOAL);
    assert!(s.data().is_completed("shell-a"));
    assert!(has_badge(&r, "freeform-wizard"));
    assert_eq!(xp(&s.apply(&done("shell-a"), noon(14))), 0);
    assert_eq!(
        s.summary_on(NaiveDate::from_ymd_opt(2026, 12, 14).unwrap())
            .lessons_total,
        5
    );
}

#[test]
fn level_up_reward() {
    let mut s = ProgressStore::in_memory(course());
    s.apply(&done("qs-1"), noon(14)); // 50
    for i in 0..4 {
        s.apply(&step("qs-1", i), noon(14)); // 90
    }
    let r = s.apply(&step("qs-1", 4), noon(14)); // 100 → level 2
    assert!(
        r.contains(&Reward::LevelUp {
            level: 2,
            title: "Point Cloud Rookie".into()
        }),
        "{r:?}"
    );
}

#[test]
fn streak_through_store_with_freeze_and_reset() {
    let mut s = ProgressStore::in_memory(course());
    let r = s.apply(&step("qs-1", 0), noon(14));
    assert!(r.contains(&Reward::StreakExtended { days: 1, best: 1 }));
    s.apply(&step("qs-1", 1), noon(15));
    s.apply(&step("qs-1", 2), noon(16));
    // Miss the 17th; the freeze covers it.
    let r = s.apply(&step("qs-1", 3), noon(18));
    assert!(r.contains(&Reward::StreakFreezeUsed {
        day: NaiveDate::from_ymd_opt(2026, 12, 17).unwrap()
    }));
    assert!(r.contains(&Reward::StreakExtended { days: 4, best: 4 }));
    assert!(has_badge(&r, "streak-3") || s.data().badges.contains_key("streak-3"));
    // Miss the 19th as well (same week, freeze used): reset.
    let r = s.apply(&step("qs-1", 4), noon(20));
    assert!(r.contains(&Reward::StreakReset { previous: 4 }));
    assert_eq!(s.data().streak.current, 1);
    assert_eq!(s.data().streak.best, 4);
}

#[test]
fn unchecking_does_not_count_as_studying() {
    let mut s = ProgressStore::in_memory(course());
    s.apply(
        &Event::StepUnchecked {
            lesson: "qs-1".into(),
            step: 0,
        },
        noon(14),
    );
    assert_eq!(s.data().streak.current, 0);
}

#[test]
fn session_ticks_count_after_five_minutes() {
    let mut s = ProgressStore::in_memory(course());
    let tick = Event::SessionTick { seconds: 120 };
    s.apply(&tick, noon(14));
    s.apply(&tick, noon(14));
    assert_eq!(s.data().streak.current, 0);
    let r = s.apply(&tick, noon(14));
    assert!(r.contains(&Reward::StreakExtended { days: 1, best: 1 }));
    assert_eq!(s.stats().minutes_studied, 6);
}

#[test]
fn study_day_uses_local_time_across_midnight() {
    let mut s = ProgressStore::in_memory(course());
    // 23:50 and 00:10 local are two different days: streak of 2.
    s.apply(&step("qs-1", 0), at(2026, 12, 14, 23, 50, -5));
    s.apply(&step("qs-1", 1), at(2026, 12, 15, 0, 10, -5));
    assert_eq!(s.data().streak.current, 2);
    let days: Vec<_> = s.data().days.keys().map(|d| d.to_string()).collect();
    assert_eq!(days, ["2026-12-14", "2026-12-15"]);
}

#[test]
fn same_instant_in_different_time_zones() {
    // 03:00 UTC on the 15th is still the 14th in New York.
    let mut ny = ProgressStore::in_memory(course());
    ny.apply(&step("qs-1", 0), at(2026, 12, 14, 22, 0, -5));
    assert!(ny
        .data()
        .days
        .contains_key(&NaiveDate::from_ymd_opt(2026, 12, 14).unwrap()));
    let mut tokyo = ProgressStore::in_memory(course());
    tokyo.apply(&step("qs-1", 0), at(2026, 12, 15, 12, 0, 9));
    assert!(tokyo
        .data()
        .days
        .contains_key(&NaiveDate::from_ymd_opt(2026, 12, 15).unwrap()));
}

#[test]
fn flying_west_does_not_break_or_double_the_streak() {
    let mut s = ProgressStore::in_memory(course());
    s.apply(&step("qs-1", 0), at(2026, 12, 15, 1, 0, 9)); // Tokyo, 15th
                                                          // Fly to Los Angeles: it is the 14th there now.
    let r = s.apply(&step("qs-1", 1), at(2026, 12, 14, 18, 0, -8));
    assert!(!r.iter().any(|x| matches!(
        x,
        Reward::StreakReset { .. } | Reward::StreakExtended { .. }
    )));
    assert_eq!(s.data().streak.current, 1);
    s.apply(&step("qs-1", 2), at(2026, 12, 16, 9, 0, -8));
    assert_eq!(s.data().streak.current, 2);
}

#[test]
fn night_owl_and_early_bird_use_local_hour() {
    let mut s = ProgressStore::in_memory(course());
    let r = s.apply(&done("qs-1"), at(2026, 12, 14, 23, 30, 1));
    assert!(has_badge(&r, "night-owl"));
    let r = s.apply(&done("qs-2"), at(2026, 12, 15, 6, 15, 1));
    assert!(has_badge(&r, "early-bird"));
    // 12:30 UTC+1 is not night.
    let mut s = ProgressStore::in_memory(course());
    let r = s.apply(&done("qs-1"), at(2026, 12, 14, 12, 30, 1));
    assert!(!has_badge(&r, "night-owl"));
}

#[test]
fn completionist() {
    let mut s = ProgressStore::in_memory(course());
    let mut last = vec![];
    for l in ["qs-1", "qs-2", "align-1", "shell-a", "ff-2"] {
        last = s.apply(&done(l), noon(14));
    }
    assert!(has_badge(&last, "completionist"));
    let st = s.stats();
    assert_eq!(st.lessons_done, 5);
    assert_eq!(st.video_minutes_done, 5 + 7 + 6 + 8 + 4);
    assert!(st.modules.iter().all(|m| m.percent() == 100));
}

#[test]
fn badges_are_awarded_once() {
    let mut s = ProgressStore::in_memory(course());
    s.apply(&done("qs-1"), noon(14));
    let r = s.apply(&done("qs-2"), noon(14));
    assert!(!has_badge(&r, "first-import"));
}

#[test]
fn save_reload_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = ProgressStore::open_in(dir.path(), course()).unwrap();
    s.record_at(step("qs-1", 0), noon(14)).unwrap();
    s.record_at(done("qs-1"), noon(14)).unwrap();
    let path = dir.path().join("progress.json");
    assert!(path.exists());
    assert!(!dir.path().join("progress.json.tmp").exists());
    let again = ProgressStore::open_in(dir.path(), course()).unwrap();
    assert_eq!(again.data(), s.data());
    assert_eq!(again.total_xp(), XP_STEP + XP_LESSON);
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(json["schema_version"], 1);
}

#[test]
fn progress_on_merged_lessons_carries_over() {
    let dir = tempfile::tempdir().unwrap();
    let mut old = course();
    old.modules[0].lessons.push(LessonInfo {
        slug: "qs-old".into(),
        minutes: 3,
    });
    let mut s = ProgressStore::open_in(dir.path(), old).unwrap();
    s.record_at(done("qs-old"), noon(14)).unwrap();
    drop(s);
    let mut new = course();
    new.renamed.insert("qs-old".into(), "qs-2".into());
    let again = ProgressStore::open_in(dir.path(), new).unwrap();
    let done: Vec<String> = again
        .data()
        .completed_lessons(again.course())
        .into_iter()
        .collect();
    assert_eq!(done, vec!["qs-2".to_string()]);
}

#[test]
fn newer_schema_and_corrupt_files_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("progress.json");
    std::fs::write(&path, r#"{"schema_version": 99}"#).unwrap();
    assert!(matches!(
        ProgressStore::open_in(dir.path(), course()),
        Err(ProgressError::TooNew { found: 99, .. })
    ));
    std::fs::write(&path, "not json").unwrap();
    assert!(matches!(
        ProgressStore::open_in(dir.path(), course()),
        Err(ProgressError::Corrupt { .. })
    ));
}

#[test]
fn minimal_old_file_loads_with_defaults() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("progress.json"), r#"{"schema_version": 1}"#).unwrap();
    let s = ProgressStore::open_in(dir.path(), course()).unwrap();
    assert_eq!(s.total_xp(), 0);
}

#[test]
fn export_import_merges_two_computers() {
    let dir = tempfile::tempdir().unwrap();
    // Laptop: studies the 14th and 15th, finishes qs-1.
    let mut laptop = ProgressStore::open_in(&dir.path().join("laptop"), course()).unwrap();
    laptop.record_at(done("qs-1"), noon(14)).unwrap();
    laptop.record_at(step("qs-1", 0), noon(15)).unwrap();
    // Desktop: studies the 16th, finishes qs-2 and answers a quiz.
    let mut desktop = ProgressStore::open_in(&dir.path().join("desktop"), course()).unwrap();
    desktop.record_at(done("qs-2"), noon(16)).unwrap();
    desktop
        .record_at(
            Event::QuizAnswered {
                lesson: "qs-2".into(),
                question: 1,
                correct: true,
            },
            noon(16),
        )
        .unwrap();

    let file = dir.path().join("export.json");
    laptop.export_to(&file).unwrap();
    let rewards = desktop.import_from(&file).unwrap();

    assert!(rewards
        .iter()
        .any(|r| matches!(r, Reward::ModuleCompleted { module, .. } if module == "quickstart")));
    assert!(has_badge(&rewards, "quick-starter"));
    assert!(has_badge(&rewards, "streak-3"));
    assert_eq!(desktop.data().streak.current, 3);
    assert_eq!(
        desktop.total_xp(),
        2 * XP_LESSON + XP_STEP + XP_QUIZ + XP_MODULE
    );
    // Importing the same file again changes nothing.
    let before = desktop.data().clone();
    assert!(desktop.import_from(&file).unwrap().is_empty());
    assert_eq!(desktop.data(), &before);
    // And the merge was saved.
    let reopened = ProgressStore::open_in(&dir.path().join("desktop"), course()).unwrap();
    assert_eq!(reopened.data(), desktop.data());
}

#[test]
fn summary_and_heatmap() {
    let mut s = ProgressStore::in_memory(course());
    s.apply(&done("qs-1"), noon(14));
    s.apply(&step("qs-1", 0), noon(15));
    let today = NaiveDate::from_ymd_opt(2026, 12, 16).unwrap(); // Wednesday
    let sum = s.summary_on(today);
    assert_eq!(sum.streak, 2);
    assert!(!sum.studied_today);
    assert_eq!(sum.lessons_done, 1);
    assert_eq!(sum.badges.len(), 1);
    let text = sum.to_string();
    assert!(text.contains("Level 1 · Point Cloud Rookie"), "{text}");
    assert!(text.contains("Streak: 2 days"), "{text}");

    let cells = s.heatmap(today, 2);
    assert_eq!(
        cells.first().unwrap().date,
        NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()
    );
    assert_eq!(cells.len(), 10);
    assert!(
        cells
            .iter()
            .find(|c| c.date.to_string() == "2026-12-14")
            .unwrap()
            .studied
    );
    assert_eq!(s.stats().xp_by_day.len(), 2);
}

#[test]
fn builtin_badges_match_real_module_ids() {
    let ids = [
        "quickstart",
        "basics",
        "alignment",
        "mesh-editing",
        "sketch-2d",
        "cad-features",
        "surfacing",
        "freeform",
        "tools-analysis-export",
        "ai-troubleshooting",
        "tips",
        "workshops",
        "academy",
    ];
    let course = CourseInfo {
        modules: ids
            .iter()
            .map(|id| ModuleInfo {
                id: id.to_string(),
                title: id.to_string(),
                lessons: vec![],
            })
            .collect(),
        shared_video: vec![],
        renamed: Default::default(),
    };
    assert_eq!(
        badges::validate(&badges::builtin(), &course),
        Vec::<String>::new()
    );
}

#[test]
fn real_catalog_course() {
    let catalog = qs_catalog::Catalog::load_embedded().unwrap();
    let course = CourseInfo::from_catalog(&catalog);
    assert_eq!(course.modules.len(), 13);
    assert_eq!(
        course
            .modules
            .iter()
            .map(|m| m.lessons.len())
            .sum::<usize>(),
        57
    );
    assert!(course.shared_video.is_empty(), "{:?}", course.shared_video);
    assert_eq!(course.distinct_lessons().len(), 57);
    // Every old one-video lesson maps to the lesson that now holds it.
    assert_eq!(course.renamed.len(), 144);
    assert_eq!(course.current_slug("loft"), "3d-sketch-surfaces");
    assert_eq!(
        badges::validate(&badges::builtin(), &course),
        Vec::<String>::new()
    );
}

#[test]
fn daily_goal_bonus_once_per_day() {
    let mut s = ProgressStore::in_memory(course());
    assert_eq!(xp(&s.apply(&done("qs-1"), noon(14))), XP_LESSON);
    let step = |n| Event::StepChecked {
        lesson: "qs-2".into(),
        step: n,
    };
    for n in 0..4 {
        assert_eq!(xp(&s.apply(&step(n), noon(14))), XP_STEP);
    }
    // 50 + 5 × 10 = 100 XP reaches the goal.
    let r = s.apply(&step(4), noon(14));
    assert_eq!(xp(&r), XP_STEP + XP_DAILY_GOAL);
    assert!(has_badge(&r, "goal-getter"));
    assert_eq!(xp(&s.apply(&step(5), noon(14))), XP_STEP, "one bonus a day");
    assert_eq!(s.data().daily_goals_met(), 1);
}

#[test]
fn perfect_lesson_bonus_needs_completion_and_is_given_once() {
    let mut s = ProgressStore::in_memory(course());
    let perfect = Event::PerfectLesson {
        lesson: "qs-1".into(),
    };
    assert_eq!(xp(&s.apply(&perfect, noon(14))), 0, "not finished yet");
    s.apply(&done("qs-1"), noon(14));
    let r = s.apply(&perfect, noon(14));
    assert_eq!(xp(&r), XP_PERFECT);
    assert!(has_badge(&r, "flawless"));
    assert_eq!(xp(&s.apply(&perfect, noon(14))), 0);
    assert_eq!(s.total_xp(), XP_LESSON + XP_PERFECT);
}
