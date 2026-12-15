use qs_fetch::{parse_samples_toml, resolve_targets, safe_unzip, LessonRef};

#[test]
fn reads_the_repository_samples_file() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/samples.toml");
    let samples = qs_fetch::load_samples_file(path.as_ref()).unwrap();
    assert!(samples.len() >= 28, "{} samples", samples.len());
    assert!(samples.iter().any(|s| s.id == "examplesfiles"));
    assert!(samples.iter().all(|s| !s.urls.is_empty()));
}

#[test]
fn rejects_bad_registries() {
    let dup = "[[sample]]\nid='a'\nurls=['https://x/a.zip']\n[[sample]]\nid='a'\nurls=['https://x/b.zip']\n";
    assert!(parse_samples_toml(dup).is_err());
    let no_urls = "[[sample]]\nid='a'\nurls=[]\n";
    assert!(parse_samples_toml(no_urls).is_err());
    let ftp = "[[sample]]\nid='a'\nurls=['ftp://x/a.zip']\n";
    assert!(parse_samples_toml(ftp).is_err());
    let traversal = "[[sample]]\nid='../a'\nurls=['https://x/a.zip']\n";
    assert!(parse_samples_toml(traversal).is_err());
    let short_hash = "[[sample]]\nid='a'\nurls=['https://x/a.zip']\nsha256='abc'\n";
    assert!(parse_samples_toml(short_hash).is_err());
    let ok = "[[sample]]\nid='a'\nurls=['https://x/a.zip']\nused_by=['l']\n";
    assert_eq!(parse_samples_toml(ok).unwrap().len(), 1);
}

#[test]
fn resolves_targets_without_repeats() {
    let samples = parse_samples_toml(
        "[[sample]]\nid='radio_panel'\nurls=['https://x/r.zip']\n\
         [[sample]]\nid='turbine'\nurls=['https://x/t.zip']\n\
         [[sample]]\nid='examplesfiles'\nurls=['https://x/e.zip']\n",
    )
    .unwrap();
    let lessons = vec![
        LessonRef {
            slug: "radio-panel-part1".into(),
            module: "academy".into(),
            samples: vec!["radio_panel".into()],
        },
        LessonRef {
            slug: "radio-panel-part2".into(),
            module: "academy".into(),
            samples: vec!["radio_panel".into()],
        },
        LessonRef {
            slug: "turbine".into(),
            module: "academy".into(),
            samples: vec!["turbine".into()],
        },
        LessonRef {
            slug: "fillet".into(),
            module: "cad-features".into(),
            samples: vec![],
        },
    ];
    let r = |t: &[&str]| {
        let t: Vec<String> = t.iter().map(|s| s.to_string()).collect();
        resolve_targets(&t, &samples, &lessons)
    };
    assert_eq!(r(&["academy"]).unwrap(), vec!["radio_panel", "turbine"]);
    assert_eq!(
        r(&["radio-panel-part1", "radio-panel-part2"]).unwrap(),
        vec!["radio_panel"]
    );
    assert_eq!(r(&["all"]).unwrap().len(), 3);
    assert!(r(&["fillet"]).unwrap().is_empty());
    assert!(r(&["nonsense"]).is_err());
}

#[test]
fn unzip_rejects_absolute_paths() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let zip_path = dir.path().join("abs.zip");
    {
        let f = std::fs::File::create(&zip_path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        w.start_file("/etc/evil", opts).unwrap();
        w.write_all(b"x").unwrap();
        w.finish().unwrap();
    }
    let out = dir.path().join("out");
    assert!(safe_unzip(&zip_path, &out).is_err());
    assert!(!out.exists(), "nothing is written for a rejected archive");
}
