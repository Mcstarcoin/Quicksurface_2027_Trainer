use super::*;

const MODULES: &str = r#"
[[module]]
id = "basics"
title = "Basics"
order = 1

[[module]]
id = "cad"
title = "CAD"
order = 2

[[path]]
id = "start"
title = "Start"
modules = ["basics"]
lessons = ["revolve"]
"#;

const SAMPLES: &str = r#"
[[sample]]
id = "part"
urls = ["https://example.com/part.zip"]
"#;

fn lesson(slug: &str, module: &str, order: u32, extra: &str) -> (String, String) {
    (
        format!("lessons/{slug}.toml"),
        format!(
            r#"
slug = "{slug}"
title = "Title of {slug}"
module = "{module}"
order = {order}
minutes = 5
difficulty = "beginner"
summary = "About {slug}"
official_url = "https://example.com/?topic={slug}"
video = {{ youtube_id = "yt{order}" }}
status = "stub"
{extra}
"#
        ),
    )
}

fn sample_catalog() -> Catalog {
    Catalog::from_sources(
        MODULES,
        SAMPLES,
        vec![
            lesson("revolve", "cad", 3, r#"tools = ["Revolve"]"#),
            lesson("import", "basics", 1, r#"samples = ["part"]"#),
            lesson(
                "fit-surface",
                "basics",
                2,
                r#"tools = ["Fit Surface", "Mesh Selection"]
prereqs = ["import"]"#,
            ),
        ],
    )
    .unwrap()
}

fn errors(c: &Catalog) -> Vec<String> {
    c.validate().errors().map(|i| i.to_string()).collect()
}

#[test]
fn embedded_content_loads_and_validates() {
    let c = Catalog::load_embedded().expect("embedded content parses");
    let report = c.validate();
    let errs: Vec<_> = report.errors().map(|i| i.to_string()).collect();
    assert!(errs.is_empty(), "validation errors:\n{}", errs.join("\n"));
    assert_eq!(c.modules().len(), 13);
    assert_eq!(c.lessons().len(), 57);
    assert_eq!(c.paths().len(), 3);
    assert!(c.samples().len() >= 28);
    assert_eq!(c.lessons_in_module("academy").count(), 18);
    assert_eq!(c.lessons()[0].slug, "get-started-part-1");
    // Both radio panel videos are parts of one project lesson.
    assert_eq!(c.lessons_using_sample("radio_panel").count(), 1);
}

#[test]
fn embedded_beginner_path() {
    let c = Catalog::load_embedded().unwrap();
    let path = c.lessons_in_path("beginner");
    assert_eq!(path.len(), 2 + 4 + 2 + 1);
    assert_eq!(path.last().unwrap().slug, "project-mechanical-part");
    assert_eq!(c.lessons_in_path("full").len(), 57);
}

#[test]
fn lookups_and_order() {
    let c = sample_catalog();
    let slugs: Vec<_> = c.lessons().iter().map(|l| l.slug.as_str()).collect();
    assert_eq!(slugs, ["import", "fit-surface", "revolve"]);
    assert_eq!(c.lesson("revolve").unwrap().module, "cad");
    assert_eq!(c.module("cad").unwrap().title, "CAD");
    assert_eq!(c.sample("part").unwrap().urls.len(), 1);
    assert!(c.lesson("nope").is_none());
    let (prev, next) = c.neighbours("fit-surface");
    assert_eq!(prev.unwrap().slug, "import");
    assert_eq!(next.unwrap().slug, "revolve");
    assert_eq!(c.module_minutes("basics"), 10);
    let path: Vec<_> = c
        .lessons_in_path("start")
        .iter()
        .map(|l| l.slug.as_str())
        .collect();
    assert_eq!(path, ["import", "fit-surface", "revolve"]);
    assert!(c.validate().is_ok(), "{:?}", errors(&c));
}

#[test]
fn search_ranks_title_first_and_filters() {
    let c = sample_catalog();
    let hits: Vec<_> = c
        .search("surface", &Filter::default())
        .iter()
        .map(|l| l.slug.clone())
        .collect();
    assert_eq!(hits, ["fit-surface"]);
    assert_eq!(c.search("", &Filter::default()).len(), 3);
    assert_eq!(c.search("title of", &Filter::default()).len(), 3);
    assert!(c.search("title zebra", &Filter::default()).is_empty());
    let f = Filter {
        module: Some("basics".into()),
        ..Default::default()
    };
    assert_eq!(c.search("", &f).len(), 2);
    let f = Filter {
        tool: Some("mesh sel".into()),
        ..Default::default()
    };
    assert_eq!(c.search("", &f)[0].slug, "fit-surface");
    let f = Filter {
        with_files: Some(true),
        ..Default::default()
    };
    assert_eq!(c.search("", &f)[0].slug, "import");
}

#[test]
fn validation_catches_broken_references() {
    let c = Catalog::from_sources(
        MODULES,
        SAMPLES,
        vec![
            lesson("revolve", "cad", 3, ""),
            lesson("import", "nowhere", 1, r#"samples = ["missing"]"#),
            lesson(
                "fit-surface",
                "basics",
                2,
                r#"prereqs = ["ghost", "fit-surface"]"#,
            ),
        ],
    )
    .unwrap();
    let errs = errors(&c).join("\n");
    assert!(errs.contains("unknown module \"nowhere\""), "{errs}");
    assert!(errs.contains("unknown sample \"missing\""), "{errs}");
    assert!(errs.contains("unknown prerequisite \"ghost\""), "{errs}");
    assert!(errs.contains("lists itself"), "{errs}");
}

#[test]
fn validation_catches_duplicates_and_file_names() {
    let mut dup = lesson("import", "basics", 2, "");
    dup.0 = "lessons/other.toml".into();
    let c = Catalog::from_sources(
        MODULES,
        SAMPLES,
        vec![lesson("import", "basics", 1, ""), dup],
    )
    .unwrap();
    let errs = errors(&c).join("\n");
    assert!(errs.contains("duplicate lesson slug \"import\""), "{errs}");
    assert!(
        errs.contains("file name should be lessons/import.toml"),
        "{errs}"
    );
}

#[test]
fn validation_checks_quiz_and_steps() {
    let extra = r#"
status = "draft"

[[steps]]
title = "Open the file"
video_at = "99:99"

[[quiz]]
q = "Which?"
choices = ["a", "b"]
answer = 2
"#;
    // `status` appears twice if we reuse the helper, so build the file by hand.
    let (name, text) = lesson("import", "basics", 1, "");
    let text = text.replace("status = \"stub\"", "") + extra;
    let c = Catalog::from_sources(MODULES, SAMPLES, vec![(name, text)]).unwrap();
    let report = c.validate();
    let errs: Vec<_> = report.errors().map(|i| i.message.clone()).collect();
    assert!(
        errs.iter().any(|e| e.contains("answer 2 is out of range")),
        "{errs:?}"
    );
    assert!(
        errs.iter().any(|e| e.contains("video_at \"99:99\"")),
        "{errs:?}"
    );
    assert!(report
        .warnings()
        .any(|w| w.message.contains("only 1 steps")));
}

#[test]
fn draft_without_steps_is_an_error() {
    let (name, text) = lesson("import", "basics", 1, "");
    let text = text.replace("status = \"stub\"", "status = \"draft\"");
    let c = Catalog::from_sources(MODULES, SAMPLES, vec![(name, text)]).unwrap();
    assert!(errors(&c).iter().any(|e| e.contains("no steps")));
}

#[test]
fn unknown_fields_are_rejected() {
    let (name, text) = lesson("import", "basics", 1, "colour = \"red\"");
    let err = Catalog::from_sources(MODULES, SAMPLES, vec![(name, text)]).unwrap_err();
    assert!(err.to_string().contains("lessons/import.toml"), "{err}");
}

#[test]
fn load_dir_matches_embedded() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let from_disk = Catalog::load_dir(&dir).unwrap();
    let embedded = Catalog::load_embedded().unwrap();
    assert_eq!(from_disk.lessons(), embedded.lessons());
    assert_eq!(from_disk.modules(), embedded.modules());
    assert_eq!(from_disk.samples(), embedded.samples());
}
