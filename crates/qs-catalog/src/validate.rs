//! Content checks run by `qs-trainer validate` and in CI.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::model::{parse_timestamp, LessonStatus};
use crate::Catalog;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Worth fixing, but the content still loads and plays.
    Warning,
    /// The content is broken and validation fails.
    Error,
}

/// One problem found in the content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub severity: Severity,
    /// Where: a file name, optionally with an item, e.g. `lessons/fillet.toml`.
    pub location: String,
    pub message: String,
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let level = match self.severity {
            Severity::Warning => "warning",
            Severity::Error => "error",
        };
        write!(f, "{level}: {}: {}", self.location, self.message)
    }
}

/// Everything `Catalog::validate` found.
#[derive(Debug, Clone, Default)]
pub struct ValidationReport {
    pub issues: Vec<Issue>,
}

impl ValidationReport {
    pub fn errors(&self) -> impl Iterator<Item = &Issue> {
        self.issues.iter().filter(|i| i.severity == Severity::Error)
    }

    pub fn warnings(&self) -> impl Iterator<Item = &Issue> {
        self.issues
            .iter()
            .filter(|i| i.severity == Severity::Warning)
    }

    /// True when there are no errors (warnings are allowed).
    pub fn is_ok(&self) -> bool {
        self.errors().next().is_none()
    }

    fn push(
        &mut self,
        severity: Severity,
        location: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.issues.push(Issue {
            severity,
            location: location.into(),
            message: message.into(),
        });
    }

    fn error(&mut self, location: impl Into<String>, message: impl Into<String>) {
        self.push(Severity::Error, location, message);
    }

    fn warn(&mut self, location: impl Into<String>, message: impl Into<String>) {
        self.push(Severity::Warning, location, message);
    }
}

/// Lesson slugs keep the site's `topic=` value, which mixes case and uses
/// `-` and `_`; anything else would make a poor file name.
fn valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn valid_url(s: &str) -> bool {
    (s.starts_with("https://") || s.starts_with("http://")) && !s.contains(char::is_whitespace)
}

fn duplicates<'a>(ids: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut seen = HashSet::new();
    let mut dups = Vec::new();
    for id in ids {
        if !seen.insert(id) && !dups.contains(&id) {
            dups.push(id);
        }
    }
    dups
}

/// Fewest steps a written lesson should have, per the authoring guide.
const MIN_STEPS: usize = 4;

impl Catalog {
    /// Checks the whole catalog and reports every problem found.
    pub fn validate(&self) -> ValidationReport {
        let mut r = ValidationReport::default();

        // Modules
        if self.modules.is_empty() {
            r.error("modules.toml", "no modules defined");
        }
        for id in duplicates(self.modules.iter().map(|m| m.id.as_str())) {
            r.error("modules.toml", format!("duplicate module id \"{id}\""));
        }
        let mut orders = HashSet::new();
        for m in &self.modules {
            if !valid_slug(&m.id) {
                r.error(
                    "modules.toml",
                    format!("module id \"{}\" has unsupported characters", m.id),
                );
            }
            if m.title.trim().is_empty() {
                r.error("modules.toml", format!("module \"{}\" has no title", m.id));
            }
            if !orders.insert(m.order) {
                r.error(
                    "modules.toml",
                    format!("module \"{}\" repeats order {}", m.id, m.order),
                );
            }
            if self.lessons_in_module(&m.id).next().is_none() {
                r.warn(
                    "modules.toml",
                    format!("module \"{}\" has no lessons", m.id),
                );
            }
        }

        // Learning paths
        for id in duplicates(self.paths.iter().map(|p| p.id.as_str())) {
            r.error("modules.toml", format!("duplicate path id \"{id}\""));
        }
        for p in &self.paths {
            let loc = format!("modules.toml (path \"{}\")", p.id);
            if p.modules.is_empty() && p.lessons.is_empty() {
                r.error(&loc, "path has no modules or lessons");
            }
            for m in &p.modules {
                if self.module(m).is_none() {
                    r.error(&loc, format!("unknown module \"{m}\""));
                }
            }
            for l in &p.lessons {
                if self.lesson(l).is_none() {
                    r.error(&loc, format!("unknown lesson \"{l}\""));
                }
            }
        }

        // Samples
        for id in duplicates(self.samples.iter().map(|s| s.id.as_str())) {
            r.error("samples.toml", format!("duplicate sample id \"{id}\""));
        }
        let used: HashSet<&str> = self
            .lessons
            .iter()
            .flat_map(|l| l.samples.iter().map(String::as_str))
            .collect();
        for s in &self.samples {
            let loc = format!("samples.toml (sample \"{}\")", s.id);
            if !valid_slug(&s.id) {
                r.error(&loc, "sample id has unsupported characters");
            }
            if s.urls.is_empty() {
                r.error(&loc, "no download URLs");
            }
            for u in &s.urls {
                if !valid_url(u) {
                    r.error(&loc, format!("not an http(s) URL: \"{u}\""));
                }
            }
            if !s.sha256.is_empty()
                && (s.sha256.len() != 64 || !s.sha256.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                r.error(&loc, "sha256 must be 64 hex digits or empty");
            }
            if !used.contains(s.id.as_str()) {
                r.warn(&loc, "not used by any lesson");
            }
        }

        // Lessons
        if self.lessons.is_empty() {
            r.error("lessons/", "no lessons found");
        }
        for slug in duplicates(self.lessons.iter().map(|l| l.slug.as_str())) {
            r.error("lessons/", format!("duplicate lesson slug \"{slug}\""));
        }
        let mut lesson_orders: HashMap<u32, &str> = HashMap::new();
        for (lesson, file) in self.lessons.iter().zip(&self.lesson_files) {
            let loc = file.as_str();
            let expected_file = format!("lessons/{}.toml", lesson.slug);
            if !valid_slug(&lesson.slug) {
                r.error(
                    loc,
                    format!("slug \"{}\" has unsupported characters", lesson.slug),
                );
            } else if *file != expected_file {
                r.error(loc, format!("file name should be {expected_file}"));
            }
            if let Some(other) = lesson_orders.insert(lesson.order, &lesson.slug) {
                r.error(
                    loc,
                    format!("order {} is also used by \"{other}\"", lesson.order),
                );
            }
            if lesson.title.trim().is_empty() {
                r.error(loc, "no title");
            }
            if self.module(&lesson.module).is_none() {
                r.error(loc, format!("unknown module \"{}\"", lesson.module));
            }
            if !valid_url(&lesson.official_url) {
                r.error(loc, "official_url is not an http(s) URL");
            }
            if lesson.video.youtube_id.trim().is_empty() {
                r.warn(loc, "no YouTube video id");
            }
            for s in &lesson.samples {
                if self.sample(s).is_none() {
                    r.error(loc, format!("unknown sample \"{s}\""));
                }
            }
            for p in &lesson.prereqs {
                if *p == lesson.slug {
                    r.error(loc, "lists itself as a prerequisite");
                } else if self.lesson(p).is_none() {
                    r.error(loc, format!("unknown prerequisite \"{p}\""));
                }
            }
            for (i, part) in lesson.parts.iter().enumerate() {
                let n = i + 1;
                if part.title.trim().is_empty() {
                    r.error(loc, format!("part {n} has no title"));
                }
                if part.youtube_id.trim().is_empty() {
                    r.error(loc, format!("part {n} has no YouTube video id"));
                }
                if !part.official_url.is_empty() && !valid_url(&part.official_url) {
                    r.error(loc, format!("part {n}: official_url is not an http(s) URL"));
                }
            }
            for old in &lesson.replaces {
                if self.lesson(old).is_some() {
                    r.error(loc, format!("replaces \"{old}\", which is still a lesson"));
                }
            }
            for (i, step) in lesson.steps.iter().enumerate() {
                let n = i + 1;
                if step.title.trim().is_empty() {
                    r.error(loc, format!("step {n} has no title"));
                }
                if step.part > 0 && step.part >= lesson.parts.len() {
                    r.error(
                        loc,
                        format!(
                            "step {n}: part {} is out of range (the lesson has {} parts)",
                            step.part,
                            lesson.parts.len()
                        ),
                    );
                }
                if !step.video_at.is_empty() && parse_timestamp(&step.video_at).is_none() {
                    r.error(
                        loc,
                        format!(
                            "step {n}: video_at \"{}\" is not mm:ss or h:mm:ss",
                            step.video_at
                        ),
                    );
                }
            }
            for (i, quiz) in lesson.quiz.iter().enumerate() {
                let n = i + 1;
                if quiz.q.trim().is_empty() {
                    r.error(loc, format!("quiz question {n} has no text"));
                }
                if quiz.choices.len() < 2 {
                    r.error(loc, format!("quiz question {n} needs at least 2 choices"));
                }
                if quiz.answer >= quiz.choices.len() {
                    r.error(
                        loc,
                        format!(
                            "quiz question {n}: answer {} is out of range (0..{})",
                            quiz.answer,
                            quiz.choices.len()
                        ),
                    );
                }
            }
            match lesson.status {
                LessonStatus::Stub => {}
                LessonStatus::Draft | LessonStatus::Verified => {
                    if lesson.steps.is_empty() {
                        r.error(
                            loc,
                            format!(
                                "status is {} but there are no steps",
                                lesson.status.as_str()
                            ),
                        );
                    } else if lesson.steps.len() < MIN_STEPS {
                        r.warn(
                            loc,
                            format!(
                                "only {} steps (aim for at least {MIN_STEPS})",
                                lesson.steps.len()
                            ),
                        );
                    }
                    if lesson.quiz.is_empty() {
                        r.warn(loc, "no quiz questions");
                    }
                }
            }
        }
        r
    }
}
