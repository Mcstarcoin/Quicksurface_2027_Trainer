//! `sync-catalog`: find new or changed tutorials and sample links on the
//! QUICKSURFACE tutorials hub and report them against `content/`.
//!
//! The parsing and diffing here are pure functions so they can be tested
//! without the network; `main.rs` does the slow fetching.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};

/// The site's throttling page.
pub const LIMIT_PAGE_MARKER: &str = "Limit Is Reached";
pub const DEFAULT_HUB: &str = "https://www.quicksurface.com/?p=quicksurface8_tutorials";

/// What one lesson page on the site says.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SitePage {
    pub slug: String,
    pub title: String,
    /// `None` when the page does not state a length.
    pub minutes: Option<u32>,
    pub youtube_id: Option<String>,
    /// Every `.zip` link on the page.
    pub zip_urls: Vec<String>,
}

/// What `content/` says about one lesson.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalLesson {
    pub slug: String,
    pub title: String,
    pub minutes: u32,
    pub youtube_id: String,
    pub samples: Vec<String>,
    /// Set when this page is one part of a combined lesson: the lesson's
    /// slug. Its samples are the whole lesson's, so a sample missing from
    /// this one page is not reported.
    pub part_of: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalContent {
    pub lessons: BTreeMap<String, LocalLesson>,
    /// Sample id -> its URLs.
    pub samples: BTreeMap<String, Vec<String>>,
}

/// One difference between the site and `content/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    NewLesson {
        slug: String,
        title: String,
        minutes: Option<u32>,
        youtube_id: Option<String>,
        zip_urls: Vec<String>,
    },
    MissingOnSite {
        slug: String,
    },
    TitleChanged {
        slug: String,
        ours: String,
        site: String,
    },
    MinutesChanged {
        slug: String,
        ours: u32,
        site: u32,
    },
    VideoChanged {
        slug: String,
        ours: String,
        site: String,
    },
    /// A ZIP link on the page that is not among the URLs of the lesson's
    /// samples. `known_as` names a sample that already has this URL.
    NewSampleLink {
        slug: String,
        url: String,
        known_as: Option<String>,
    },
    /// A sample of ours whose URLs no longer appear on the lesson's page.
    SampleLinkGone {
        slug: String,
        sample: String,
    },
    FetchFailed {
        slug: String,
        error: String,
    },
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

/// Lesson slugs linked from the hub, in page order, without repeats.
pub fn parse_hub(html: &str) -> Vec<String> {
    static TOPIC: OnceLock<Regex> = OnceLock::new();
    let topic = re(&TOPIC, r"[?&](?:amp;)?topic=([A-Za-z0-9_.\-%]+)");
    let doc = Html::parse_document(html);
    let a = Selector::parse("a[href]").expect("selector");
    let mut out: Vec<String> = Vec::new();
    for el in doc.select(&a) {
        let href = el.value().attr("href").unwrap_or_default();
        if !href.contains("quicksurface8_tutorials") {
            continue;
        }
        if let Some(c) = topic.captures(href) {
            let slug = c[1].to_string();
            if !out.contains(&slug) {
                out.push(slug);
            }
        }
    }
    out
}

/// Pull the facts out of one lesson page.
pub fn parse_lesson_page(slug: &str, html: &str) -> SitePage {
    static MINUTES: OnceLock<Regex> = OnceLock::new();
    static YT: OnceLock<Regex> = OnceLock::new();
    static ZIP: OnceLock<Regex> = OnceLock::new();
    let minutes = re(&MINUTES, r"(?i)approximately\s+(\d+)\s*min");
    let yt = re(
        &YT,
        r"(?:youtube(?:-nocookie)?\.com/(?:embed/|watch\?v=|v/)|youtu\.be/)([A-Za-z0-9_-]{11})",
    );
    let zip = re(&ZIP, r#"(?i)https?://[^\s"'<>()]+?\.zip\b"#);

    let doc = Html::parse_document(html);
    let mut title = String::new();
    for sel in [
        ".tutorial-title",
        "article h1",
        "main h1",
        "h1",
        "h2",
        "title",
    ] {
        let s = Selector::parse(sel).expect("selector");
        if let Some(el) = doc.select(&s).next() {
            let t = normalize(&el.text().collect::<String>());
            if !t.is_empty() {
                title = t;
                break;
            }
        }
    }
    let text = doc.root_element().text().collect::<String>();
    let mut zip_urls: Vec<String> = Vec::new();
    for m in zip.find_iter(html) {
        let u = m.as_str().replace("&amp;", "&");
        if !zip_urls.contains(&u) {
            zip_urls.push(u);
        }
    }
    SitePage {
        slug: slug.to_string(),
        title,
        minutes: minutes.captures(&text).and_then(|c| c[1].parse().ok()),
        youtube_id: yt.captures(html).map(|c| c[1].to_string()),
        zip_urls,
    }
}

/// Collapse whitespace.
pub fn normalize(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `http` and `https` versions of a link count as the same link.
fn same_link(a: &str, b: &str) -> bool {
    let strip = |s: &str| {
        s.trim_start_matches("https://")
            .trim_start_matches("http://")
            .to_ascii_lowercase()
    };
    strip(a) == strip(b)
}

/// Compare what the site shows with what `content/` has.
/// `failed` lists slugs that could not be fetched, with the reason.
pub fn diff(
    hub_slugs: &[String],
    pages: &[SitePage],
    failed: &[(String, String)],
    local: &LocalContent,
) -> Vec<Change> {
    let mut out = Vec::new();
    let on_site: BTreeSet<&str> = hub_slugs.iter().map(String::as_str).collect();

    for page in pages {
        let Some(ours) = local.lessons.get(&page.slug) else {
            out.push(Change::NewLesson {
                slug: page.slug.clone(),
                title: page.title.clone(),
                minutes: page.minutes,
                youtube_id: page.youtube_id.clone(),
                zip_urls: page.zip_urls.clone(),
            });
            continue;
        };
        if ours.part_of.is_some() && ours.title.is_empty() {
            // A page folded into a lesson without a part of its own.
            continue;
        }
        if !page.title.is_empty() && !normalize(&ours.title).eq_ignore_ascii_case(&page.title) {
            out.push(Change::TitleChanged {
                slug: page.slug.clone(),
                ours: ours.title.clone(),
                site: page.title.clone(),
            });
        }
        if let Some(m) = page.minutes {
            if m != ours.minutes {
                out.push(Change::MinutesChanged {
                    slug: page.slug.clone(),
                    ours: ours.minutes,
                    site: m,
                });
            }
        }
        if let Some(id) = &page.youtube_id {
            if *id != ours.youtube_id {
                out.push(Change::VideoChanged {
                    slug: page.slug.clone(),
                    ours: ours.youtube_id.clone(),
                    site: id.clone(),
                });
            }
        }
        let our_urls: Vec<&String> = ours
            .samples
            .iter()
            .filter_map(|id| local.samples.get(id))
            .flatten()
            .collect();
        for url in &page.zip_urls {
            if !our_urls.iter().any(|u| same_link(u, url)) {
                let known_as = local
                    .samples
                    .iter()
                    .find(|(_, urls)| urls.iter().any(|u| same_link(u, url)))
                    .map(|(id, _)| id.clone());
                out.push(Change::NewSampleLink {
                    slug: page.slug.clone(),
                    url: url.clone(),
                    known_as,
                });
            }
        }
        for id in ours.samples.iter().filter(|_| ours.part_of.is_none()) {
            let urls = local.samples.get(id).cloned().unwrap_or_default();
            let shown = urls
                .iter()
                .any(|u| page.zip_urls.iter().any(|p| same_link(u, p)));
            if !shown {
                out.push(Change::SampleLinkGone {
                    slug: page.slug.clone(),
                    sample: id.clone(),
                });
            }
        }
    }
    for (slug, error) in failed {
        out.push(Change::FetchFailed {
            slug: slug.clone(),
            error: error.clone(),
        });
    }
    if !hub_slugs.is_empty() {
        for slug in local.lessons.keys() {
            if !on_site.contains(slug.as_str()) {
                out.push(Change::MissingOnSite { slug: slug.clone() });
            }
        }
    }
    out
}

/// A human-readable report for a pull request or an issue.
pub fn markdown_report(hub: &str, pages_checked: usize, changes: &[Change]) -> String {
    let mut s = format!(
        "# Catalog sync report\n\nHub: {hub}\nLesson pages checked: {pages_checked}\nDifferences: {}\n\n",
        changes.len()
    );
    if changes.is_empty() {
        s.push_str("Everything on the site matches `content/`.\n");
        return s;
    }
    for c in changes {
        let line = match c {
            Change::NewLesson {
                slug,
                title,
                minutes,
                youtube_id,
                zip_urls,
            } => format!(
                "- **New lesson** `{slug}`: \"{title}\", {} min, video {}, samples: {}",
                minutes.map_or("?".to_string(), |m| m.to_string()),
                youtube_id.as_deref().unwrap_or("none"),
                if zip_urls.is_empty() {
                    "none".to_string()
                } else {
                    zip_urls.join(", ")
                }
            ),
            Change::MissingOnSite { slug } => {
                format!("- **No longer on the hub**: `{slug}`")
            }
            Change::TitleChanged { slug, ours, site } => {
                format!("- Title of `{slug}`: ours \"{ours}\", site \"{site}\"")
            }
            Change::MinutesChanged { slug, ours, site } => {
                format!("- Length of `{slug}`: ours {ours} min, site {site} min")
            }
            Change::VideoChanged { slug, ours, site } => {
                format!("- Video of `{slug}`: ours `{ours}`, site `{site}`")
            }
            Change::NewSampleLink {
                slug,
                url,
                known_as,
            } => match known_as {
                Some(id) => format!(
                    "- `{slug}` links {url}, which is sample `{id}`; add `{id}` to the lesson's samples"
                ),
                None => format!("- **New sample link** on `{slug}`: {url}"),
            },
            Change::SampleLinkGone { slug, sample } => format!(
                "- `{slug}` uses sample `{sample}`, but the page no longer links it"
            ),
            Change::FetchFailed { slug, error } => {
                format!("- Could not check `{slug}`: {error}")
            }
        };
        s.push_str(&line);
        s.push('\n');
    }
    s
}

#[derive(Deserialize)]
struct LessonFile {
    slug: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    minutes: u32,
    #[serde(default)]
    video: Option<VideoFile>,
    #[serde(default)]
    samples: Vec<String>,
    #[serde(default)]
    parts: Vec<PartFile>,
    #[serde(default)]
    replaces: Vec<String>,
}

#[derive(Deserialize)]
struct PartFile {
    #[serde(default)]
    title: String,
    #[serde(default)]
    youtube_id: String,
    #[serde(default)]
    official_url: String,
    #[serde(default)]
    minutes: u32,
}

/// The hub topic a lesson page URL points at.
fn topic_of(url: &str) -> Option<&str> {
    url.split(['?', '&'])
        .find_map(|kv| kv.strip_prefix("topic="))
        .filter(|t| !t.is_empty())
}

#[derive(Deserialize)]
struct VideoFile {
    #[serde(default)]
    youtube_id: String,
}

#[derive(Deserialize)]
struct SamplesFile {
    #[serde(default)]
    sample: Vec<SampleFile>,
}

#[derive(Deserialize)]
struct SampleFile {
    id: String,
    #[serde(default)]
    urls: Vec<String>,
}

/// Read `content/lessons/*.toml` and `content/samples.toml`.
pub fn load_content(dir: &Path) -> Result<LocalContent, String> {
    let mut content = LocalContent::default();
    let samples_path = dir.join("samples.toml");
    let text = std::fs::read_to_string(&samples_path)
        .map_err(|e| format!("{}: {e}", samples_path.display()))?;
    let samples: SamplesFile =
        toml::from_str(&text).map_err(|e| format!("{}: {e}", samples_path.display()))?;
    for s in samples.sample {
        content.samples.insert(s.id, s.urls);
    }
    let lessons_dir = dir.join("lessons");
    let entries =
        std::fs::read_dir(&lessons_dir).map_err(|e| format!("{}: {e}", lessons_dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|x| x != "toml") {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let l: LessonFile =
            toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        if l.parts.is_empty() {
            content.lessons.insert(
                l.slug.clone(),
                LocalLesson {
                    slug: l.slug,
                    title: l.title,
                    minutes: l.minutes,
                    youtube_id: l.video.map(|v| v.youtube_id).unwrap_or_default(),
                    samples: l.samples,
                    part_of: None,
                },
            );
            continue;
        }
        // A combined lesson: each part is one page on the site.
        for part in &l.parts {
            let Some(topic) = topic_of(&part.official_url) else {
                continue;
            };
            content.lessons.insert(
                topic.to_string(),
                LocalLesson {
                    slug: topic.to_string(),
                    title: part.title.clone(),
                    minutes: part.minutes,
                    youtube_id: part.youtube_id.clone(),
                    samples: l.samples.clone(),
                    part_of: Some(l.slug.clone()),
                },
            );
        }
        // Pages that only repeat another part's video are folded in too.
        for old in &l.replaces {
            content
                .lessons
                .entry(old.clone())
                .or_insert_with(|| LocalLesson {
                    slug: old.clone(),
                    part_of: Some(l.slug.clone()),
                    ..Default::default()
                });
        }
    }
    Ok(content)
}

/// The URL of one lesson page.
pub fn lesson_url(hub: &str, slug: &str) -> String {
    let sep = if hub.contains('?') { '&' } else { '?' };
    format!("{hub}{sep}topic={slug}")
}

#[cfg(test)]
mod tests;
