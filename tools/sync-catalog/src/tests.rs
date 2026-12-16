use super::*;

const HUB: &str = r#"<html><body>
<nav>
  <a href="https://www.quicksurface.com/?p=quicksurface8_tutorials&amp;topic=get-started-lesson-1">Lesson 1</a>
  <a href="/?p=quicksurface8_tutorials&topic=fillet">Fillet</a>
  <a href="/?p=quicksurface8_tutorials&topic=fillet">Fillet again</a>
  <a href="/?p=quicksurface8_tutorials&topic=brand-new">New</a>
  <a href="/?p=other&topic=ignored">Other</a>
</nav></body></html>"#;

const FILLET: &str = r#"<html><head><title>Tutorials | QUICKSURFACE</title></head><body>
<h1>  Fillet </h1>
<p>Learn fillets. (approximately 6 minutes)</p>
<iframe src="https://www.youtube.com/embed/abcdefghijk?rel=0"></iframe>
<p>Download the <a href="http://www.mesh2surface.com/samples/mill_turn_QSF.zip">sample</a>
and also <a href="https://www.quicksurface.com/samples/extra.zip">this one</a>.</p>
</body></html>"#;

fn local() -> LocalContent {
    let mut c = LocalContent::default();
    c.samples.insert(
        "mill_turn_QSF".into(),
        vec!["http://www.mesh2surface.com/samples/mill_turn_QSF.zip".into()],
    );
    c.samples.insert(
        "watch_QSF".into(),
        vec!["http://www.mesh2surface.com/samples/watch_QSF.zip".into()],
    );
    c.lessons.insert(
        "fillet".into(),
        LocalLesson {
            slug: "fillet".into(),
            title: "Fillet".into(),
            minutes: 5,
            youtube_id: "abcdefghijk".into(),
            samples: vec!["mill_turn_QSF".into(), "watch_QSF".into()],
            part_of: None,
        },
    );
    c.lessons.insert(
        "get-started-lesson-1".into(),
        LocalLesson {
            slug: "get-started-lesson-1".into(),
            title: "Get started - Lesson 1".into(),
            ..Default::default()
        },
    );
    c.lessons.insert(
        "retired".into(),
        LocalLesson {
            slug: "retired".into(),
            ..Default::default()
        },
    );
    c
}

#[test]
fn hub_links_in_order_without_repeats() {
    assert_eq!(
        parse_hub(HUB),
        vec!["get-started-lesson-1", "fillet", "brand-new"]
    );
}

#[test]
fn lesson_page_facts() {
    let p = parse_lesson_page("fillet", FILLET);
    assert_eq!(p.title, "Fillet");
    assert_eq!(p.minutes, Some(6));
    assert_eq!(p.youtube_id.as_deref(), Some("abcdefghijk"));
    assert_eq!(
        p.zip_urls,
        vec![
            "http://www.mesh2surface.com/samples/mill_turn_QSF.zip",
            "https://www.quicksurface.com/samples/extra.zip"
        ]
    );
    let bare = parse_lesson_page("x", "<h1>X</h1><p>no video</p>");
    assert_eq!(bare.minutes, None);
    assert_eq!(bare.youtube_id, None);
}

#[test]
fn diff_finds_every_kind_of_change() {
    let hub = parse_hub(HUB);
    let pages = vec![
        parse_lesson_page("fillet", FILLET),
        parse_lesson_page(
            "brand-new",
            "<h1>Brand new</h1><a href='https://youtu.be/ZZZZZZZZZZZ'>v</a>",
        ),
    ];
    let failed = vec![("get-started-lesson-1".to_string(), "HTTP 500".to_string())];
    let changes = diff(&hub, &pages, &failed, &local());
    let has = |pred: &dyn Fn(&Change) -> bool| changes.iter().any(pred);
    assert!(has(
        &|c| matches!(c, Change::NewLesson { slug, youtube_id, .. }
        if slug == "brand-new" && youtube_id.as_deref() == Some("ZZZZZZZZZZZ"))
    ));
    assert!(has(&|c| matches!(
        c,
        Change::MinutesChanged {
            ours: 5,
            site: 6,
            ..
        }
    )));
    assert!(has(
        &|c| matches!(c, Change::NewSampleLink { url, known_as: None, .. }
        if url.ends_with("extra.zip"))
    ));
    assert!(has(
        &|c| matches!(c, Change::SampleLinkGone { sample, .. } if sample == "watch_QSF")
    ));
    assert!(has(
        &|c| matches!(c, Change::MissingOnSite { slug } if slug == "retired")
    ));
    assert!(has(
        &|c| matches!(c, Change::FetchFailed { slug, .. } if slug == "get-started-lesson-1")
    ));
    // Same title, same video, and the http/https of a known link: no noise.
    assert!(!has(&|c| matches!(c, Change::TitleChanged { .. })));
    assert!(!has(&|c| matches!(c, Change::VideoChanged { .. })));
    assert_eq!(changes.len(), 6, "{changes:#?}");

    let md = markdown_report("hub", 2, &changes);
    assert!(md.contains("**New lesson** `brand-new`"));
    assert!(md.contains("Differences: 6"));
}

#[test]
fn https_twin_of_a_known_link_is_not_new() {
    let mut c = local();
    c.lessons.get_mut("fillet").unwrap().samples = vec!["mill_turn_QSF".into()];
    let page = SitePage {
        slug: "fillet".into(),
        title: "Fillet".into(),
        minutes: Some(5),
        youtube_id: Some("abcdefghijk".into()),
        zip_urls: vec!["https://www.mesh2surface.com/samples/mill_turn_QSF.zip".into()],
    };
    assert!(diff(&[], &[page], &[], &c).is_empty());
}

#[test]
fn reads_the_repository_content() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../content");
    let c = load_content(dir.as_ref()).unwrap();
    // Combined lessons list one entry per site page (part).
    assert!(c.lessons.len() >= 146, "{}", c.lessons.len());
    let shell = &c.lessons["1-creating-solid-shell-of-free-form-surfaces-with-QUICKSURFACE"];
    assert_eq!(shell.part_of.as_deref(), Some("auto-surfacing-and-shells"));
    assert!(c.samples.contains_key("examplesfiles"));
    assert!(c.lessons.values().any(|l| !l.youtube_id.is_empty()));
}

#[test]
fn a_part_page_does_not_miss_the_other_parts_samples() {
    let mut c = local();
    c.lessons.get_mut("fillet").unwrap().part_of = Some("fillets-and-chamfers".into());
    let page = SitePage {
        slug: "fillet".into(),
        title: "Fillet".into(),
        minutes: Some(5),
        youtube_id: Some("abcdefghijk".into()),
        zip_urls: vec!["https://www.mesh2surface.com/samples/mill_turn_QSF.zip".into()],
    };
    assert!(diff(&[], &[page], &[], &c).is_empty());
}

#[test]
fn topic_from_page_url() {
    assert_eq!(
        topic_of("https://www.quicksurface.com/?p=quicksurface8_tutorials&topic=loft"),
        Some("loft")
    );
    assert_eq!(topic_of("https://www.quicksurface.com/?p=x"), None);
}

#[test]
fn lesson_urls() {
    assert_eq!(
        lesson_url(DEFAULT_HUB, "fillet"),
        "https://www.quicksurface.com/?p=quicksurface8_tutorials&topic=fillet"
    );
    assert_eq!(lesson_url("http://x/hub", "a"), "http://x/hub?topic=a");
}
