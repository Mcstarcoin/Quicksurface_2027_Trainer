//! Builds the window's [`Course`] from `qs-catalog`, the lesson content
//! compiled into the binary.
//!
//! Most lessons have no written steps yet (WS5 writes them), so a demo mode
//! can give one lesson clearly marked demo steps and a quiz to show off the
//! player. Tests use it too.

use crate::backend::{
    ContentStatus, Course, Difficulty, LearningPath, Lesson, Module, QuizQuestion, Sample, Step,
};

pub const DEMO_LESSON: &str = "get-started-lesson-1";

/// Load the embedded catalog.
pub fn load_embedded(demo: bool) -> Result<Course, String> {
    let cat = qs_catalog::Catalog::load_embedded().map_err(|e| e.to_string())?;
    let mut course = from_catalog(&cat);
    if demo {
        add_demo(&mut course);
    }
    Ok(course)
}

/// Load the embedded catalog with the demo lesson. For tests and demos.
pub fn load_course() -> Course {
    load_embedded(true).expect("embedded catalog loads")
}

pub fn add_demo(course: &mut Course) {
    if let Some(l) = course.lessons.iter_mut().find(|l| l.slug == DEMO_LESSON) {
        if l.steps.is_empty() {
            add_demo_content(l);
            course.demo_lesson = Some(DEMO_LESSON.to_string());
        }
    }
}

pub fn from_catalog(cat: &qs_catalog::Catalog) -> Course {
    let modules = cat
        .modules()
        .iter()
        .enumerate()
        .map(|(i, m)| Module {
            id: m.id.clone(),
            title: m.title.clone(),
            number: i + 1,
            description: m.description.clone(),
        })
        .collect();

    let lessons = cat
        .lessons()
        .iter()
        .map(|l| Lesson {
            slug: l.slug.clone(),
            title: l.title.clone(),
            module: l.module.clone(),
            site_group: l.site_group.clone(),
            order: l.order,
            minutes: l.minutes,
            difficulty: match l.difficulty {
                qs_catalog::Difficulty::Beginner => Difficulty::Beginner,
                qs_catalog::Difficulty::Intermediate => Difficulty::Intermediate,
                qs_catalog::Difficulty::Advanced => Difficulty::Advanced,
            },
            summary: l.summary.clone(),
            official_url: l.official_url.clone(),
            youtube_id: Some(l.video.youtube_id.clone()).filter(|s| !s.is_empty()),
            tools: l.tools.clone(),
            samples: l.samples.clone(),
            builtin_example: l.builtin_example.clone(),
            prereqs: l.prereqs.clone(),
            status: match l.status {
                qs_catalog::LessonStatus::Stub => ContentStatus::Stub,
                qs_catalog::LessonStatus::Draft => ContentStatus::Draft,
                qs_catalog::LessonStatus::Verified => ContentStatus::Verified,
            },
            version_note: l.version_note.clone(),
            steps: l
                .steps
                .iter()
                .map(|s| Step {
                    title: s.title.clone(),
                    body: s.body.clone(),
                    menu_path: s.menu_path.clone(),
                    expect: s.expect.clone(),
                    tip: s.tip.clone(),
                    video_at: s.video_at.clone(),
                })
                .collect(),
            quiz: l
                .quiz
                .iter()
                .map(|q| QuizQuestion {
                    q: q.q.clone(),
                    choices: q.choices.clone(),
                    answer: q.answer,
                })
                .collect(),
        })
        .collect();

    let samples = cat
        .samples()
        .iter()
        .map(|s| Sample {
            id: s.id.clone(),
            urls: s.urls.clone(),
        })
        .collect();

    let paths = cat
        .paths()
        .iter()
        .map(|p| LearningPath {
            id: p.id.clone(),
            title: p.title.clone(),
            description: p.description.clone(),
            lessons: cat
                .lessons_in_path(&p.id)
                .into_iter()
                .map(|l| l.slug.clone())
                .collect(),
        })
        .collect();

    Course {
        modules,
        lessons,
        samples,
        paths,
        demo_lesson: None,
    }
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
        assert_eq!(c.demo_lesson.as_deref(), Some(DEMO_LESSON));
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
