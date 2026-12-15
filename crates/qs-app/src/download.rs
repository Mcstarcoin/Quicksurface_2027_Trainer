//! `qs-trainer download`: fetch sample files from the command line.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use qs_catalog::Catalog;
use qs_fetch::{resolve_targets, FetchConfig, Fetcher, LessonRef, Progress, SampleSource};

pub struct Options {
    pub offline: bool,
    pub data: Option<PathBuf>,
    pub print_hashes: bool,
}

/// The app's data folder: `$QS_TRAINER_DATA`, else the OS data folder
/// (for example `%APPDATA%\qs-trainer\data` on Windows).
pub fn default_data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("QS_TRAINER_DATA") {
        return Some(PathBuf::from(dir));
    }
    directories::ProjectDirs::from("", "", "qs-trainer").map(|p| p.data_dir().to_path_buf())
}

pub fn run(catalog: &Catalog, targets: &[String], opts: Options) -> ExitCode {
    let Some(data) = opts.data.or_else(default_data_dir) else {
        eprintln!("error: cannot find a data folder; pass --data DIR");
        return ExitCode::FAILURE;
    };
    let samples: Vec<SampleSource> = catalog
        .samples()
        .iter()
        .map(|s| SampleSource {
            id: s.id.clone(),
            urls: s.urls.clone(),
            sha256: s.sha256.clone(),
            size_bytes: s.size_bytes,
        })
        .collect();
    let lessons: Vec<LessonRef> = catalog
        .lessons()
        .iter()
        .map(|l| LessonRef {
            slug: l.slug.clone(),
            module: l.module.clone(),
            samples: l.samples.clone(),
        })
        .collect();
    let ids = match resolve_targets(targets, &samples, &lessons) {
        Ok(ids) => ids,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    // Lessons that use files shipped with QUICKSURFACE need no download.
    for t in targets {
        if let Some(l) = catalog.lesson(t) {
            if l.samples.is_empty() && !l.builtin_example.is_empty() {
                println!(
                    "{}: uses a built-in example; in QUICKSURFACE open {}",
                    l.slug, l.builtin_example
                );
            } else if l.samples.is_empty() {
                println!("{}: has no sample file", l.slug);
            }
        }
    }
    if ids.is_empty() {
        return ExitCode::SUCCESS;
    }

    let mut config = FetchConfig::new(&data);
    config.offline = opts.offline;
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: cannot start the async runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!(
        "Downloading {} sample file(s) into {}",
        ids.len(),
        config.samples_dir().display()
    );
    let fetcher = match Fetcher::new(config, samples) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    let mut failed = Vec::new();
    runtime.block_on(async {
        for (n, id) in ids.iter().enumerate() {
            let tag = format!("[{}/{}] {id}", n + 1, ids.len());
            let res = fetcher.ensure_with(id, |p| report(&tag, &p)).await;
            if let Err(e) = res {
                failed.push((id.clone(), e.to_string()));
            }
        }
    });

    let ok = ids.len() - failed.len();
    println!("\n{ok} of {} sample file(s) ready.", ids.len());
    for (id, e) in &failed {
        eprintln!("  failed: {id}: {e}");
    }

    if opts.print_hashes {
        let index = runtime.block_on(fetcher.index());
        println!("\n# Hashes for content/samples.toml");
        for id in &ids {
            if let Some(e) = index.samples.get(id) {
                println!(
                    "{id}: sha256 = \"{}\", size_bytes = {}  # from {}",
                    e.sha256, e.size_bytes, e.url
                );
            }
        }
    }

    if failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn report(tag: &str, p: &Progress) {
    match p {
        Progress::Cached => println!("{tag}: already downloaded"),
        Progress::RateLimited { host, wait } if *wait >= Duration::from_secs(1) => {
            println!(
                "{tag}: waiting {}s to be gentle with {host}",
                wait.as_secs()
            )
        }
        Progress::Connecting { url } => println!("{tag}: fetching {url}"),
        Progress::Retrying {
            attempt,
            wait,
            reason,
        } => println!(
            "{tag}: {reason}; retry {attempt} in {:.0}s",
            wait.as_secs_f32()
        ),
        Progress::FallingBack { from, reason } => {
            println!("{tag}: {from} did not work ({reason}); trying the next source")
        }
        Progress::Done { dir } => println!("{tag}: ready in {}", dir.display()),
        Progress::Failed { message } => println!("{tag}: FAILED: {message}"),
        _ => {}
    }
}
