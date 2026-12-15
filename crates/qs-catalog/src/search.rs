//! Simple keyword search with filters.

use crate::model::{Difficulty, Lesson, LessonStatus};
use crate::Catalog;

/// Narrows a search. Every field left as `None` matches everything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub module: Option<String>,
    /// A tool name; matched case-insensitively as a substring.
    pub tool: Option<String>,
    pub difficulty: Option<Difficulty>,
    pub status: Option<LessonStatus>,
    /// Only lessons with a stated length of at most this many minutes.
    pub max_minutes: Option<u32>,
    /// Only lessons that have a sample download or a built-in example.
    pub with_files: Option<bool>,
}

impl Filter {
    pub fn matches(&self, lesson: &Lesson) -> bool {
        if self.module.as_ref().is_some_and(|m| *m != lesson.module) {
            return false;
        }
        if let Some(tool) = &self.tool {
            let tool = tool.to_lowercase();
            if !lesson
                .tools
                .iter()
                .any(|t| t.to_lowercase().contains(&tool))
            {
                return false;
            }
        }
        if self.difficulty.is_some_and(|d| d != lesson.difficulty) {
            return false;
        }
        if self.status.is_some_and(|s| s != lesson.status) {
            return false;
        }
        if let Some(max) = self.max_minutes {
            if lesson.minutes == 0 || lesson.minutes > max {
                return false;
            }
        }
        if self.with_files.is_some_and(|w| w != lesson.has_files()) {
            return false;
        }
        true
    }
}

/// How well one lesson matches every word of the query; `None` if any word
/// is missing. Title hits count most, then tools, then the rest.
fn score(lesson: &Lesson, terms: &[String]) -> Option<u32> {
    let title = lesson.title.to_lowercase();
    let tools: Vec<String> = lesson.tools.iter().map(|t| t.to_lowercase()).collect();
    let slug = lesson.slug.to_lowercase();
    let rest = format!(
        "{} {} {} {}",
        lesson.summary, lesson.site_group, lesson.builtin_example, lesson.module
    )
    .to_lowercase();
    let steps: String = lesson
        .steps
        .iter()
        .map(|s| format!("{} {} {} ", s.title, s.body, s.menu_path))
        .collect::<String>()
        .to_lowercase();

    let mut total = 0;
    for term in terms {
        let mut s = 0;
        if title.contains(term.as_str()) {
            s += 10;
        }
        if tools.iter().any(|t| t.contains(term.as_str())) {
            s += 6;
        }
        if slug.contains(term.as_str()) {
            s += 3;
        }
        if rest.contains(term.as_str()) {
            s += 2;
        }
        if steps.contains(term.as_str()) {
            s += 1;
        }
        if s == 0 {
            return None;
        }
        total += s;
    }
    Some(total)
}

impl Catalog {
    /// Lessons matching every word of `query` (case-insensitive) and the
    /// filter, best first. An empty query lists every lesson that passes the
    /// filter, in course order.
    pub fn search(&self, query: &str, filter: &Filter) -> Vec<&Lesson> {
        let terms: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let mut hits: Vec<(u32, usize, &Lesson)> = self
            .lessons
            .iter()
            .enumerate()
            .filter(|(_, l)| filter.matches(l))
            .filter_map(|(i, l)| score(l, &terms).map(|s| (s, i, l)))
            .collect();
        hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        hits.into_iter().map(|(_, _, l)| l).collect()
    }
}
