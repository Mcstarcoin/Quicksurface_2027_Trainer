//! Builds the window's [`Course`] from `qs-catalog`, the lesson content
//! compiled into the binary.

use crate::backend::{
    ContentStatus, Course, Difficulty, LearningPath, Lesson, Module, Part, QuizQuestion, Sample,
    Step,
};

/// Load the embedded catalog.
pub fn load_embedded() -> Result<Course, String> {
    let cat = qs_catalog::Catalog::load_embedded().map_err(|e| e.to_string())?;
    Ok(from_catalog(&cat))
}

/// Load the embedded catalog, panicking if it is broken. For tests.
pub fn load_course() -> Course {
    load_embedded().expect("embedded catalog loads")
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
            parts: l
                .parts
                .iter()
                .map(|p| Part {
                    title: p.title.clone(),
                    youtube_id: p.youtube_id.clone(),
                    official_url: p.official_url.clone(),
                    minutes: p.minutes,
                })
                .collect(),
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
                    youtube_id: Some(l.step_youtube_id(s).to_string()).filter(|s| !s.is_empty()),
                    part: (!l.parts.is_empty()).then_some(s.part),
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_loads_whole_course() {
        let c = load_course();
        assert_eq!(c.modules.len(), 13);
        assert_eq!(c.lessons.len(), 57);
        assert_eq!(c.paths.len(), 3);
        assert_eq!(c.path("full").unwrap().lessons.len(), 57);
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
        assert_eq!(p.lessons.first().unwrap(), "get-started-part-1");
        assert_eq!(p.lessons.last().unwrap(), "project-mechanical-part");
    }

    #[test]
    fn first_lesson_has_steps_and_quiz() {
        let c = load_course();
        let l = c.lesson("get-started-part-1").unwrap();
        assert!(!l.steps.is_empty());
        assert_eq!(l.parts.len(), 3);
        assert!(l
            .steps
            .iter()
            .all(|s| s.youtube_id.is_some() && s.part.is_some()));
        assert!(l.quiz.iter().all(|q| q.answer < q.choices.len()));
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
