//! The sample registry: `content/samples.toml` and the lesson files that
//! point at it.

use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{FetchError, Result};

/// One downloadable sample ZIP, as listed in `content/samples.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleSource {
    pub id: String,
    /// Tried in order.
    pub urls: Vec<String>,
    /// Hex SHA-256 of the ZIP; empty until the first verified download.
    #[serde(default)]
    pub sha256: String,
    /// Size of the ZIP in bytes; 0 if unknown.
    #[serde(default)]
    pub size_bytes: u64,
}

#[derive(Deserialize)]
struct SamplesFile {
    #[serde(default)]
    sample: Vec<SampleSource>,
}

/// Parse the text of a `samples.toml` (`[[sample]]` tables).
pub fn parse_samples_toml(text: &str) -> Result<Vec<SampleSource>> {
    let file: SamplesFile =
        toml::from_str(text).map_err(|e| FetchError::Registry(e.to_string()))?;
    let mut seen = HashSet::new();
    for s in &file.sample {
        if !seen.insert(s.id.as_str()) {
            return Err(FetchError::Registry(format!(
                "duplicate sample id `{}`",
                s.id
            )));
        }
        if s.urls.is_empty() {
            return Err(FetchError::NoUrls { id: s.id.clone() });
        }
        for u in &s.urls {
            let parsed = url::Url::parse(u).map_err(|e| {
                FetchError::Registry(format!("sample `{}`: bad URL `{u}`: {e}", s.id))
            })?;
            if !matches!(parsed.scheme(), "http" | "https") {
                return Err(FetchError::Registry(format!(
                    "sample `{}`: only http and https URLs are allowed, got `{u}`",
                    s.id
                )));
            }
        }
        if !s.sha256.is_empty()
            && (s.sha256.len() != 64 || !s.sha256.chars().all(|c| c.is_ascii_hexdigit()))
        {
            return Err(FetchError::Registry(format!(
                "sample `{}`: sha256 must be 64 hex characters",
                s.id
            )));
        }
        if !is_safe_id(&s.id) {
            return Err(FetchError::Registry(format!(
                "sample id `{}` may only use letters, digits, `-` and `_`",
                s.id
            )));
        }
    }
    Ok(file.sample)
}

/// Read and parse a `samples.toml` file.
pub fn load_samples_file(path: &Path) -> Result<Vec<SampleSource>> {
    let text = std::fs::read_to_string(path).map_err(|e| FetchError::io(path, e))?;
    parse_samples_toml(&text)
}

/// Sample ids become folder names, so keep them boring.
pub(crate) fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// What the downloader needs to know about a lesson: its slug, its module
/// and the sample ids it uses. Build these from the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LessonRef {
    pub slug: String,
    pub module: String,
    pub samples: Vec<String>,
}

/// Turn CLI targets into sample ids, in order and without repeats.
///
/// A target is `all`, a sample id, a lesson slug or a module id. Shared ZIPs
/// (one sample used by several lessons) come out once.
pub fn resolve_targets(
    targets: &[String],
    samples: &[SampleSource],
    lessons: &[LessonRef],
) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    let push = |id: &str, out: &mut Vec<String>| {
        if !out.iter().any(|x| x == id) {
            out.push(id.to_string());
        }
    };
    for t in targets {
        if t == "all" {
            for s in samples {
                push(&s.id, &mut out);
            }
        } else if samples.iter().any(|s| &s.id == t) {
            push(t, &mut out);
        } else if let Some(l) = lessons.iter().find(|l| &l.slug == t) {
            for id in &l.samples {
                push(id, &mut out);
            }
        } else if lessons.iter().any(|l| &l.module == t) {
            for l in lessons.iter().filter(|l| &l.module == t) {
                for id in &l.samples {
                    push(id, &mut out);
                }
            }
        } else {
            return Err(FetchError::UnknownTarget(t.clone()));
        }
    }
    for id in &out {
        if !samples.iter().any(|s| &s.id == id) {
            return Err(FetchError::UnknownSample(id.clone()));
        }
    }
    Ok(out)
}
