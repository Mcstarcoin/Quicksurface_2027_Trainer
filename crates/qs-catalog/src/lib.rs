//! The qs-trainer course catalog.
//!
//! Lesson content lives as TOML in the repository's `content/` folder and is
//! compiled into the binary, so the app works offline from the first launch:
//!
//! - `content/modules.toml`: modules (`[[module]]`) and learning paths (`[[path]]`)
//! - `content/samples.toml`: downloadable sample files (`[[sample]]`)
//! - `content/lessons/<slug>.toml`: one lesson each; a lesson can combine
//!   several tutorial videos as `[[parts]]`
//!
//! ```
//! let catalog = qs_catalog::Catalog::load_embedded().unwrap();
//! assert!(catalog.validate().is_ok());
//! let lesson = catalog.lesson("fillets-chamfers-helixes").unwrap();
//! assert_eq!(catalog.module(&lesson.module).unwrap().id, "cad-features");
//! assert_eq!(lesson.parts.len(), 3);
//! ```

mod model;
mod search;
mod validate;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use include_dir::{include_dir, Dir};

pub use model::{
    parse_timestamp, Difficulty, LearningPath, Lesson, LessonStatus, Module, Part, QuizQuestion,
    Sample, Step, Video,
};
pub use search::Filter;
pub use validate::{Issue, Severity, ValidationReport};

use model::{ModulesFile, SamplesFile};

static CONTENT: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../../content");

/// Errors while reading content files.
#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    #[error("missing content file {0}")]
    Missing(String),
    #[error("cannot read {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("{path} is not valid UTF-8")]
    Utf8 { path: String },
    #[error("cannot parse {path}: {source}")]
    Parse {
        path: String,
        #[source]
        source: Box<toml::de::Error>,
    },
}

/// The whole course: modules, learning paths, lessons and sample files.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    modules: Vec<Module>,
    paths: Vec<LearningPath>,
    lessons: Vec<Lesson>,
    samples: Vec<Sample>,
    /// File name (relative to the content folder) of each lesson, same index as `lessons`.
    lesson_files: Vec<String>,
    module_idx: HashMap<String, usize>,
    lesson_idx: HashMap<String, usize>,
    sample_idx: HashMap<String, usize>,
    path_idx: HashMap<String, usize>,
}

impl Catalog {
    /// Loads the content compiled into the binary.
    pub fn load_embedded() -> Result<Self, CatalogError> {
        let read = |name: &str| -> Result<String, CatalogError> {
            let file = CONTENT
                .get_file(name)
                .ok_or_else(|| CatalogError::Missing(name.to_string()))?;
            file.contents_utf8()
                .map(str::to_owned)
                .ok_or_else(|| CatalogError::Utf8 {
                    path: name.to_string(),
                })
        };
        let modules = read("modules.toml")?;
        let samples = read("samples.toml")?;
        let mut lessons = Vec::new();
        if let Some(dir) = CONTENT.get_dir("lessons") {
            for file in dir.files() {
                let name = file.path().to_string_lossy().replace('\\', "/");
                if !name.ends_with(".toml") {
                    continue;
                }
                let text = file
                    .contents_utf8()
                    .ok_or_else(|| CatalogError::Utf8 { path: name.clone() })?;
                lessons.push((name, text.to_owned()));
            }
        }
        Self::from_sources(&modules, &samples, lessons)
    }

    /// Loads content from a folder on disk laid out like `content/`, so
    /// lesson authors can check their work without rebuilding.
    pub fn load_dir(dir: impl AsRef<Path>) -> Result<Self, CatalogError> {
        let dir = dir.as_ref();
        let read = |path: PathBuf| -> Result<String, CatalogError> {
            std::fs::read_to_string(&path).map_err(|source| CatalogError::Io {
                path: path.display().to_string(),
                source,
            })
        };
        let modules = read(dir.join("modules.toml"))?;
        let samples = read(dir.join("samples.toml"))?;
        let lessons_dir = dir.join("lessons");
        let mut lessons = Vec::new();
        if lessons_dir.is_dir() {
            let entries = std::fs::read_dir(&lessons_dir).map_err(|source| CatalogError::Io {
                path: lessons_dir.display().to_string(),
                source,
            })?;
            for entry in entries {
                let entry = entry.map_err(|source| CatalogError::Io {
                    path: lessons_dir.display().to_string(),
                    source,
                })?;
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                    continue;
                }
                let name = format!("lessons/{}", entry.file_name().to_string_lossy());
                lessons.push((name, read(path)?));
            }
        }
        Self::from_sources(&modules, &samples, lessons)
    }

    /// Builds a catalog from file contents: `lessons` holds
    /// `(file name, contents)` pairs, file names like `lessons/<slug>.toml`.
    pub fn from_sources(
        modules_toml: &str,
        samples_toml: &str,
        lessons: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Self, CatalogError> {
        let parse_err = |path: &str| {
            let path = path.to_string();
            move |source| CatalogError::Parse {
                path,
                source: Box::new(source),
            }
        };
        let mf: ModulesFile = toml::from_str(modules_toml).map_err(parse_err("modules.toml"))?;
        let sf: SamplesFile = toml::from_str(samples_toml).map_err(parse_err("samples.toml"))?;
        let mut parsed = Vec::new();
        for (name, text) in lessons {
            let lesson: Lesson = toml::from_str(&text).map_err(parse_err(&name))?;
            parsed.push((name, lesson));
        }

        let mut modules = mf.module;
        modules.sort_by_key(|m| m.order);
        let module_order: HashMap<&str, u32> =
            modules.iter().map(|m| (m.id.as_str(), m.order)).collect();
        // Lessons in course order: by module, then by site order. Lessons in
        // unknown modules go last (validation reports them).
        parsed.sort_by(|(an, a), (bn, b)| {
            let am = module_order.get(a.module.as_str()).unwrap_or(&u32::MAX);
            let bm = module_order.get(b.module.as_str()).unwrap_or(&u32::MAX);
            (am, a.order, an).cmp(&(bm, b.order, bn))
        });
        let (lesson_files, lessons): (Vec<_>, Vec<_>) = parsed.into_iter().unzip();

        let mut catalog = Catalog {
            modules,
            paths: mf.path,
            lessons,
            samples: sf.sample,
            lesson_files,
            ..Default::default()
        };
        catalog.reindex();
        Ok(catalog)
    }

    fn reindex(&mut self) {
        // The first entry wins on duplicates; validation reports them.
        fn index<T>(items: &[T], key: impl Fn(&T) -> &str) -> HashMap<String, usize> {
            let mut map = HashMap::new();
            for (i, item) in items.iter().enumerate() {
                map.entry(key(item).to_string()).or_insert(i);
            }
            map
        }
        self.module_idx = index(&self.modules, |m| &m.id);
        self.lesson_idx = index(&self.lessons, |l| &l.slug);
        self.sample_idx = index(&self.samples, |s| &s.id);
        self.path_idx = index(&self.paths, |p| &p.id);
    }

    /// Modules in course order.
    pub fn modules(&self) -> &[Module] {
        &self.modules
    }

    pub fn module(&self, id: &str) -> Option<&Module> {
        self.module_idx.get(id).map(|&i| &self.modules[i])
    }

    /// All lessons in course order (by module, then site order).
    pub fn lessons(&self) -> &[Lesson] {
        &self.lessons
    }

    pub fn lesson(&self, slug: &str) -> Option<&Lesson> {
        self.lesson_idx.get(slug).map(|&i| &self.lessons[i])
    }

    /// Lessons of one module, in order.
    pub fn lessons_in_module<'a>(&'a self, module_id: &'a str) -> impl Iterator<Item = &'a Lesson> {
        self.lessons.iter().filter(move |l| l.module == module_id)
    }

    /// The lesson before and after `slug` in course order.
    pub fn neighbours(&self, slug: &str) -> (Option<&Lesson>, Option<&Lesson>) {
        match self.lesson_idx.get(slug) {
            Some(&i) => (
                i.checked_sub(1).map(|j| &self.lessons[j]),
                self.lessons.get(i + 1),
            ),
            None => (None, None),
        }
    }

    pub fn samples(&self) -> &[Sample] {
        &self.samples
    }

    pub fn sample(&self, id: &str) -> Option<&Sample> {
        self.sample_idx.get(id).map(|&i| &self.samples[i])
    }

    /// Lessons that use a sample file.
    pub fn lessons_using_sample<'a>(
        &'a self,
        sample_id: &'a str,
    ) -> impl Iterator<Item = &'a Lesson> {
        self.lessons
            .iter()
            .filter(move |l| l.samples.iter().any(|s| s == sample_id))
    }

    pub fn paths(&self) -> &[LearningPath] {
        &self.paths
    }

    pub fn path(&self, id: &str) -> Option<&LearningPath> {
        self.path_idx.get(id).map(|&i| &self.paths[i])
    }

    /// The lessons of a learning path in study order, without repeats:
    /// its modules' lessons in turn, then its extra lessons.
    pub fn lessons_in_path(&self, path_id: &str) -> Vec<&Lesson> {
        let Some(path) = self.path(path_id) else {
            return Vec::new();
        };
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for module in &path.modules {
            for lesson in self.lessons_in_module(module) {
                if seen.insert(lesson.slug.as_str()) {
                    out.push(lesson);
                }
            }
        }
        for slug in &path.lessons {
            if let Some(lesson) = self.lesson(slug) {
                if seen.insert(lesson.slug.as_str()) {
                    out.push(lesson);
                }
            }
        }
        out
    }

    /// Total stated video minutes of a module.
    pub fn module_minutes(&self, module_id: &str) -> u32 {
        self.lessons_in_module(module_id).map(|l| l.minutes).sum()
    }
}

#[cfg(test)]
mod tests;
