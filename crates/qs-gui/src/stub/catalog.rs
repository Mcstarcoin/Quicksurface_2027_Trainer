//! Stand-in for `qs-catalog`: builds a [`Course`] from the catalog captured
//! on 2026-12-15 (146 lessons, 13 modules, 28 sample ZIPs).
//!
//! Lessons have no written steps yet (that is WS5's job), so one lesson gets
//! clearly marked demo steps and a demo quiz to exercise the player.

use serde::Deserialize;

use crate::backend::{
    ContentStatus, Course, Difficulty, LearningPath, Lesson, Module, QuizQuestion, Sample, Step,
};

const FIXTURE: &str = include_str!("../../fixtures/catalog.json");

#[derive(Deserialize)]
struct RawCatalog {
    modules: Vec<RawModule>,
    samples: Vec<RawSample>,
    lessons: Vec<RawLesson>,
}

#[derive(Deserialize)]
struct RawModule {
    id: String,
    title: String,
}

#[derive(Deserialize)]
struct RawSample {
    id: String,
    urls: Vec<String>,
}

#[derive(Deserialize)]
struct RawLesson {
    order: u32,
    module: String,
    site_group: String,
    slug: String,
    title: String,
    minutes: Option<u32>,
    summary: String,
    official_url: String,
    youtube_id: Option<String>,
    #[serde(default)]
    samples: Vec<String>,
    #[serde(default)]
    builtin_example: Option<String>,
}

pub const DEMO_LESSON: &str = "get-started-lesson-1";

/// Load the embedded fixture. Panics only if the fixture in the repo is broken,
/// which the unit tests catch.
pub fn load_course() -> Course {
    let raw: RawCatalog = serde_json::from_str(FIXTURE).expect("fixture catalog parses");

    let modules = raw
        .modules
        .into_iter()
        .enumerate()
        .map(|(i, m)| Module {
            id: m.id,
            title: m.title,
            number: i + 1,
        })
        .collect::<Vec<_>>();

    let mut lessons = raw
        .lessons
        .into_iter()
        .map(|l| {
            let difficulty = match l.module.as_str() {
                "quickstart" | "basics" | "alignment" => Difficulty::Beginner,
                "academy" | "workshops" => Difficulty::Advanced,
                _ => Difficulty::Intermediate,
            };
            Lesson {
                slug: l.slug,
                title: l.title,
                module: l.module,
                site_group: l.site_group,
                order: l.order,
                minutes: l.minutes.unwrap_or(0),
                difficulty,
                summary: l.summary,
                official_url: l.official_url,
                youtube_id: l.youtube_id.filter(|s| !s.is_empty()),
                tools: Vec::new(),
                samples: l.samples,
                builtin_example: l.builtin_example.unwrap_or_default(),
                prereqs: Vec::new(),
                status: ContentStatus::Stub,
                steps: Vec::new(),
                quiz: Vec::new(),
            }
        })
        .collect::<Vec<_>>();

    // Keep course order: module order, then the site's order.
    let module_rank = |id: &str| {
        modules
            .iter()
            .position(|m| m.id == id)
            .unwrap_or(usize::MAX)
    };
    lessons.sort_by_key(|l| (module_rank(&l.module), l.order));

    if let Some(demo) = lessons.iter_mut().find(|l| l.slug == DEMO_LESSON) {
        add_demo_content(demo);
    }

    let samples = raw
        .samples
        .into_iter()
        .map(|s| Sample {
            id: s.id,
            urls: s.urls,
        })
        .collect();

    let paths = build_paths(&modules, &lessons);

    Course {
        modules,
        lessons,
        samples,
        paths,
    }
}

fn build_paths(modules: &[Module], lessons: &[Lesson]) -> Vec<LearningPath> {
    let in_modules = |ids: &[&str]| -> Vec<String> {
        lessons
            .iter()
            .filter(|l| ids.contains(&l.module.as_str()))
            .map(|l| l.slug.clone())
            .collect()
    };

    let mut beginner = in_modules(&["quickstart", "basics", "alignment"]);
    beginner.extend(
        ["beginner-course-1", "intermediate-course-2"]
            .iter()
            .filter(|s| lessons.iter().any(|l| l.slug == **s))
            .map(|s| s.to_string()),
    );

    let all_modules: Vec<&str> = modules.iter().map(|m| m.id.as_str()).collect();

    vec![
        LearningPath {
            id: "beginner".into(),
            title: "Beginner path".into(),
            description: "Quickstart, Basics and Alignment, then two guided Academy projects."
                .into(),
            lessons: beginner,
        },
        LearningPath {
            id: "full".into(),
            title: "Full course".into(),
            description: "Every module in order, from first import to full projects.".into(),
            lessons: in_modules(&all_modules),
        },
        LearningPath {
            id: "workshop".into(),
            title: "Workshop track".into(),
            description: "Project-based lessons only: live workshops and Academy projects.".into(),
            lessons: in_modules(&["workshops", "academy"]),
        },
    ]
}

/// Placeholder content so the player has something to show. Marked as demo
/// in the UI; WS5 replaces it with steps written from the video.
fn add_demo_content(lesson: &mut Lesson) {
    lesson.status = ContentStatus::Draft;
    lesson.tools = vec!["Import".into(), "View controls".into()];
    let step = |title: &str, body: &str, menu: &str, expect: &str, tip: &str, at: &str| Step {
        title: title.into(),
        body: body.into(),
        menu_path: menu.into(),
        expect: expect.into(),
        tip: tip.into(),
        video_at: at.into(),
    };
    lesson.steps = vec![
        step(
            "Open the example scan",
            "Load the example that ships with QUICKSURFACE.",
            "Help > Examples > Lego block",
            "A grey scanned mesh appears in the 3D view.",
            "",
            "00:30",
        ),
        step(
            "Look around the model",
            "Rotate, pan and zoom until you can see every face of the part.",
            "",
            "You can view the part from all sides.",
            "Use the view buttons to snap to standard views.",
            "01:10",
        ),
        step(
            "Find the main toolbars",
            "Follow the video and locate the tools it uses for this project.",
            "",
            "You know where each tool in the video lives.",
            "",
            "",
        ),
        step(
            "Follow the project to the end",
            "Work along with the video until you have the finished CAD model.",
            "",
            "A solid CAD body sits on top of the scan.",
            "Pause the video after each step and catch up.",
            "",
        ),
    ];
    lesson.quiz = vec![QuizQuestion {
        q: "Where do the built-in example files live?".into(),
        choices: vec![
            "File > Open recent".into(),
            "Help > Examples".into(),
            "Tools > Options".into(),
        ],
        answer: 1,
    }];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_loads_whole_course() {
        let c = load_course();
        assert_eq!(c.modules.len(), 13);
        assert_eq!(c.lessons.len(), 146);
        assert_eq!(c.paths.len(), 3);
        assert_eq!(c.path("full").unwrap().lessons.len(), 146);
        // Every sample id a lesson uses is known.
        for l in &c.lessons {
            for s in &l.samples {
                assert!(c.samples.iter().any(|x| &x.id == s), "{} -> {}", l.slug, s);
            }
            assert!(c.module(&l.module).is_some());
        }
    }

    #[test]
    fn beginner_path_ends_with_academy_projects() {
        let c = load_course();
        let p = c.path("beginner").unwrap();
        assert_eq!(p.lessons.first().unwrap(), "get-started-lesson-1");
        assert_eq!(p.lessons.last().unwrap(), "intermediate-course-2");
    }

    #[test]
    fn demo_lesson_has_steps() {
        let c = load_course();
        let l = c.lesson(DEMO_LESSON).unwrap();
        assert!(!l.steps.is_empty());
        assert!(l.quiz[0].answer < l.quiz[0].choices.len());
    }

    #[test]
    fn next_prev_and_search() {
        let c = load_course();
        let first = &c.lessons[0];
        assert!(c.prev_lesson(&first.slug).is_none());
        let second = c.next_lesson(&first.slug).unwrap();
        assert_eq!(c.prev_lesson(&second.slug).unwrap().slug, first.slug);
        assert!(c.next_lesson(&c.lessons.last().unwrap().slug).is_none());
        assert!(!c.search("turbine").is_empty());
        assert!(c.search("   ").is_empty());
    }
}
