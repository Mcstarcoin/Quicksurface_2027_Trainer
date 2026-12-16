//! The small view of the course that the progress engine needs.
//!
//! The app builds a [`CourseInfo`] from the lesson catalog, so this crate does
//! not depend on `qs-catalog`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// One lesson as the progress engine sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonInfo {
    pub slug: String,
    /// Video length in minutes, 0 when not stated.
    #[serde(default)]
    pub minutes: u32,
}

/// One module (a group of lessons in course order).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleInfo {
    pub id: String,
    pub title: String,
    pub lessons: Vec<LessonInfo>,
}

/// The course structure: modules, lessons and lessons that share one video.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourseInfo {
    pub modules: Vec<ModuleInfo>,
    /// Groups of lesson slugs that are the same video. Completing one completes
    /// the whole group, and the lesson XP is given once.
    #[serde(default)]
    pub shared_video: Vec<Vec<String>>,
    /// Old lesson slugs that were merged into a newer lesson, mapped to
    /// that lesson's slug, so progress saved under an old slug still counts.
    #[serde(default)]
    pub renamed: std::collections::BTreeMap<String, String>,
}

impl CourseInfo {
    pub fn module(&self, id: &str) -> Option<&ModuleInfo> {
        self.modules.iter().find(|m| m.id == id)
    }

    /// Every module that lists this lesson.
    pub fn modules_of<'a>(&'a self, slug: &'a str) -> impl Iterator<Item = &'a ModuleInfo> + 'a {
        self.modules
            .iter()
            .filter(move |m| m.lessons.iter().any(|l| l.slug == slug))
    }

    pub fn lesson(&self, slug: &str) -> Option<&LessonInfo> {
        self.modules
            .iter()
            .flat_map(|m| m.lessons.iter())
            .find(|l| l.slug == slug)
    }

    /// The current slug for a lesson that may have been merged into another.
    pub fn current_slug<'a>(&'a self, slug: &'a str) -> &'a str {
        self.renamed.get(slug).map(String::as_str).unwrap_or(slug)
    }

    /// The lesson and every lesson that shares its video.
    pub fn twins(&self, slug: &str) -> Vec<String> {
        let slug = self.current_slug(slug);
        let mut out = vec![slug.to_string()];
        for group in &self.shared_video {
            if group.iter().any(|s| s == slug) {
                for s in group {
                    if !out.contains(s) {
                        out.push(s.clone());
                    }
                }
            }
        }
        out
    }

    /// A stable id for the lesson's video group (the smallest slug in it).
    pub fn canonical(&self, slug: &str) -> String {
        self.twins(slug).into_iter().min().unwrap_or_default()
    }

    /// Distinct lessons, counting a shared video once.
    pub fn distinct_lessons(&self) -> BTreeSet<String> {
        self.modules
            .iter()
            .flat_map(|m| m.lessons.iter())
            .map(|l| self.canonical(&l.slug))
            .collect()
    }
}

impl CourseInfo {
    /// Build from the lesson catalog. Lessons with the same YouTube video are
    /// grouped as one shared video.
    pub fn from_catalog(catalog: &qs_catalog::Catalog) -> Self {
        let modules = catalog
            .modules()
            .iter()
            .map(|m| ModuleInfo {
                id: m.id.clone(),
                title: m.title.clone(),
                lessons: catalog
                    .lessons_in_module(&m.id)
                    .map(|l| LessonInfo {
                        slug: l.slug.clone(),
                        minutes: l.minutes,
                    })
                    .collect(),
            })
            .collect();
        let mut by_video: std::collections::BTreeMap<&str, Vec<String>> = Default::default();
        for l in catalog.lessons() {
            if !l.video.youtube_id.is_empty() {
                by_video
                    .entry(&l.video.youtube_id)
                    .or_default()
                    .push(l.slug.clone());
            }
        }
        let shared_video = by_video.into_values().filter(|g| g.len() > 1).collect();
        let renamed = catalog
            .lessons()
            .iter()
            .flat_map(|l| l.replaces.iter().map(|old| (old.clone(), l.slug.clone())))
            .collect();
        Self {
            modules,
            shared_video,
            renamed,
        }
    }
}
