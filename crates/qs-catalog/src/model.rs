//! The content contract: the shapes of `content/modules.toml`,
//! `content/samples.toml` and `content/lessons/<slug>.toml`.

use serde::{Deserialize, Serialize};

/// One course module, in `modules.toml` as `[[module]]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Module {
    pub id: String,
    pub title: String,
    /// Position on the course map, from 1.
    pub order: u32,
    #[serde(default)]
    pub description: String,
}

/// A learning path, in `modules.toml` as `[[path]]`: whole modules plus
/// any extra single lessons, in the order given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LearningPath {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub modules: Vec<String>,
    #[serde(default)]
    pub lessons: Vec<String>,
}

/// One downloadable sample file, in `samples.toml` as `[[sample]]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub id: String,
    /// Tried in order until one works.
    pub urls: Vec<String>,
    /// Hex SHA-256, empty until the first verified download.
    #[serde(default)]
    pub sha256: String,
    /// Size in bytes, 0 until the first verified download.
    #[serde(default)]
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Difficulty {
    Beginner,
    Intermediate,
    Advanced,
}

impl Difficulty {
    pub fn as_str(self) -> &'static str {
        match self {
            Difficulty::Beginner => "beginner",
            Difficulty::Intermediate => "intermediate",
            Difficulty::Advanced => "advanced",
        }
    }
}

/// How far a lesson's written content has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LessonStatus {
    /// Generated from the site catalog: no steps or quiz yet.
    Stub,
    /// Steps and quiz written from the video, not yet tried in QUICKSURFACE.
    Draft,
    /// Tried step by step in QUICKSURFACE.
    Verified,
}

impl LessonStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            LessonStatus::Stub => "stub",
            LessonStatus::Draft => "draft",
            LessonStatus::Verified => "verified",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Video {
    pub youtube_id: String,
}

impl Video {
    /// The YouTube watch URL, starting at `at` ("mm:ss" or "h:mm:ss") if given.
    pub fn url(&self, at: Option<&str>) -> String {
        let base = format!("https://www.youtube.com/watch?v={}", self.youtube_id);
        match at.and_then(parse_timestamp) {
            Some(secs) if secs > 0 => format!("{base}&t={secs}s"),
            _ => base,
        }
    }
}

/// Parses "ss", "mm:ss" or "h:mm:ss" into seconds.
pub fn parse_timestamp(s: &str) -> Option<u32> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut total: u32 = 0;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let n: u32 = part.parse().ok()?;
        if i > 0 && n >= 60 {
            return None;
        }
        total = total.checked_mul(60)?.checked_add(n)?;
    }
    Some(total)
}

/// One numbered instruction in a lesson.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// Menu path or toolbar button, e.g. "Mesh > Selection > Brush".
    #[serde(default)]
    pub menu_path: String,
    /// What the learner should see when the step worked.
    #[serde(default)]
    pub expect: String,
    #[serde(default)]
    pub tip: String,
    /// Video timestamp, "mm:ss" or "h:mm:ss"; empty if none.
    #[serde(default)]
    pub video_at: String,
    /// Index into the lesson's `parts`, from 0. Ignored when the lesson
    /// has no parts.
    #[serde(default)]
    pub part: usize,
}

/// One official tutorial that a lesson covers, in the lesson as
/// `[[parts]]`. A lesson that combines several tutorials lists one part
/// for each, and each step names its part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub title: String,
    pub youtube_id: String,
    /// The tutorial's page on the official site.
    #[serde(default)]
    pub official_url: String,
    /// Video length in minutes, 0 if not known.
    #[serde(default)]
    pub minutes: u32,
}

/// One multiple-choice question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuizQuestion {
    pub q: String,
    pub choices: Vec<String>,
    /// Index into `choices`, from 0.
    pub answer: usize,
}

/// One lesson, from `content/lessons/<slug>.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lesson {
    /// Same as the site's `topic=` value.
    pub slug: String,
    pub title: String,
    /// A module id from `modules.toml`.
    pub module: String,
    /// The sidebar group on the official site.
    #[serde(default)]
    pub site_group: String,
    /// The lesson's position in the official site's order, unique across
    /// the course. Lessons in a module are shown in this order.
    pub order: u32,
    /// Video length stated on the site, 0 if not stated.
    #[serde(default)]
    pub minutes: u32,
    pub difficulty: Difficulty,
    #[serde(default)]
    pub summary: String,
    pub official_url: String,
    pub video: Video,
    /// QUICKSURFACE tools the lesson covers.
    #[serde(default)]
    pub tools: Vec<String>,
    /// Sample ids from `samples.toml`.
    #[serde(default)]
    pub samples: Vec<String>,
    /// Menu path of an example shipped with QUICKSURFACE, e.g.
    /// "Help > Examples > Lego block"; empty if none.
    #[serde(default)]
    pub builtin_example: String,
    /// Lessons recommended first (soft: never locks).
    #[serde(default)]
    pub prereqs: Vec<String>,
    pub status: LessonStatus,
    /// Optional note about differences in newer QUICKSURFACE versions.
    #[serde(default)]
    pub version_note: String,
    /// The official tutorials this lesson covers, in order. Empty for a
    /// lesson made from a single tutorial (`video` and `official_url`).
    #[serde(default)]
    pub parts: Vec<Part>,
    /// Slugs of older lessons merged into this one, so earlier progress
    /// carries over.
    #[serde(default)]
    pub replaces: Vec<String>,
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default)]
    pub quiz: Vec<QuizQuestion>,
}

impl Lesson {
    /// The YouTube URL of the lesson video, starting at `at` if given.
    pub fn video_url(&self, at: Option<&str>) -> String {
        self.video.url(at)
    }

    /// The YouTube id of the video a step belongs to: its part's video, or
    /// the lesson video when the lesson has no parts.
    pub fn step_youtube_id(&self, step: &Step) -> &str {
        match self.parts.get(step.part) {
            Some(p) if !self.parts.is_empty() => &p.youtube_id,
            _ => &self.video.youtube_id,
        }
    }

    /// The part a step belongs to, if the lesson has parts.
    pub fn step_part(&self, step: &Step) -> Option<&Part> {
        self.parts.get(step.part)
    }

    /// The YouTube URL for a step, at its timestamp.
    pub fn step_video_url(&self, step: &Step) -> String {
        let at = (!step.video_at.is_empty()).then_some(step.video_at.as_str());
        Video {
            youtube_id: self.step_youtube_id(step).to_string(),
        }
        .url(at)
    }

    pub fn has_files(&self) -> bool {
        !self.samples.is_empty() || !self.builtin_example.is_empty()
    }
}

/// `modules.toml` as a whole.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ModulesFile {
    #[serde(default)]
    pub module: Vec<Module>,
    #[serde(default)]
    pub path: Vec<LearningPath>,
}

/// `samples.toml` as a whole.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SamplesFile {
    #[serde(default)]
    pub sample: Vec<Sample>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps() {
        assert_eq!(parse_timestamp("01:42"), Some(102));
        assert_eq!(parse_timestamp("1:02:03"), Some(3723));
        assert_eq!(parse_timestamp("45"), Some(45));
        assert_eq!(parse_timestamp(""), None);
        assert_eq!(parse_timestamp("1:60"), None);
        assert_eq!(parse_timestamp("a:10"), None);
        assert_eq!(parse_timestamp("1::2"), None);
        assert_eq!(parse_timestamp("1:2:3:4"), None);
    }

    #[test]
    fn video_url_with_offset() {
        let v = Video {
            youtube_id: "abc".into(),
        };
        assert_eq!(v.url(None), "https://www.youtube.com/watch?v=abc");
        assert_eq!(
            v.url(Some("01:42")),
            "https://www.youtube.com/watch?v=abc&t=102s"
        );
        assert_eq!(v.url(Some("bad")), "https://www.youtube.com/watch?v=abc");
    }
}
