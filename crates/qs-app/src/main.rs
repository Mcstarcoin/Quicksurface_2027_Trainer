//! `qs-trainer`: a guided training course for QUICKSURFACE.
//!
//! With no subcommand it opens the desktop window (`qs-gui`); the
//! subcommands list and check lesson content from the command line.

// Release builds on Windows are GUI programs, so double-clicking the
// installed app opens no console window. `console::attach` reconnects
// output to the terminal when it is run from one.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod download;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use qs_catalog::{Catalog, Filter, Lesson, LessonStatus};

mod progress;

#[derive(Parser)]
#[command(
    name = "qs-trainer",
    version,
    about = "A guided training course for QUICKSURFACE"
)]
struct Cli {
    /// Read lesson content from this folder instead of the built-in copy
    /// (a folder laid out like the repository's content/).
    #[arg(long, global = true, value_name = "DIR")]
    content: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// List modules, or the lessons of one module or of the search results.
    List {
        /// Only lessons of this module (see `qs-trainer list` for ids).
        #[arg(long, short)]
        module: Option<String>,
        /// Only lessons with this status: stub, draft or verified.
        #[arg(long, value_parser = parse_status)]
        status: Option<LessonStatus>,
        /// Only lessons of this learning path: beginner, full or workshops.
        #[arg(long, short)]
        path: Option<String>,
        /// Keywords to search for in titles, tools and summaries.
        query: Vec<String>,
    },
    /// Show one lesson with its files, steps and quiz.
    Show {
        /// The lesson slug, as shown by `list`.
        slug: String,
    },
    /// Download sample files: `all`, a module id, a lesson slug or a sample id.
    Download {
        /// What to download, for example `all`, `basics`, `fillet` or `turbine`.
        #[arg(required = true)]
        targets: Vec<String>,
        /// Use only files already on disk; never touch the network.
        #[arg(long)]
        offline: bool,
        /// Data folder (default: the OS data folder, or $QS_TRAINER_DATA).
        #[arg(long, value_name = "DIR")]
        data_dir: Option<PathBuf>,
        /// Afterwards, print sha256 and size_bytes for content/samples.toml.
        #[arg(long)]
        print_hashes: bool,
    },
    /// Check all lesson content and report problems.
    Validate {
        /// Fail on warnings too.
        #[arg(long)]
        strict: bool,
    },
    /// Show your level, XP, streak and badges, or update your progress.
    Progress {
        /// Keep progress.json in this folder instead of the app's data folder.
        #[arg(long, value_name = "DIR")]
        data_dir: Option<PathBuf>,
        #[command(subcommand)]
        action: Option<progress::Action>,
    },
}

fn parse_status(s: &str) -> Result<LessonStatus, String> {
    match s {
        "stub" => Ok(LessonStatus::Stub),
        "draft" => Ok(LessonStatus::Draft),
        "verified" => Ok(LessonStatus::Verified),
        _ => Err(format!("unknown status \"{s}\" (stub, draft or verified)")),
    }
}

#[cfg(windows)]
mod console {
    /// Send output to the console of the terminal that started us, if any.
    pub fn attach() {
        use windows_sys::Win32::System::Console::{
            AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE,
        };
        // SAFETY: plain Win32 calls with no pointers. If output is already
        // going somewhere (redirected to a file or pipe) leave it alone;
        // failure to attach (no parent console) is fine and ignored.
        unsafe {
            if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
                AttachConsole(ATTACH_PARENT_PROCESS);
            }
        }
    }
}

fn main() -> ExitCode {
    #[cfg(windows)]
    console::attach();
    let cli = Cli::parse();
    let loaded = match &cli.content {
        Some(dir) => Catalog::load_dir(dir),
        None => Catalog::load_embedded(),
    };
    let catalog = match loaded {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    match cli.command {
        None => {
            // No subcommand: open the desktop window.
            match qs_gui::run_with(catalog.clone()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    // No display (for example over SSH): show the overview instead.
                    eprintln!("Could not open the window: {e}\n");
                    print_modules(&catalog);
                    println!("\nRun `qs-trainer --help` for commands.");
                    ExitCode::FAILURE
                }
            }
        }
        Some(Command::List {
            module,
            status,
            path,
            query,
        }) => list(&catalog, module, status, path, &query.join(" ")),
        Some(Command::Show { slug }) => show(&catalog, &slug),
        Some(Command::Validate { strict }) => validate(&catalog, strict),
        Some(Command::Download {
            targets,
            offline,
            data_dir,
            print_hashes,
        }) => download::run(
            &catalog,
            &targets,
            download::Options {
                offline,
                data: data_dir,
                print_hashes,
            },
        ),
        Some(Command::Progress { data_dir, action }) => {
            progress::run(&catalog, data_dir.as_deref(), action)
        }
    }
}

fn minutes(m: u32) -> String {
    if m == 0 {
        "  ?".to_string()
    } else {
        format!("{m:>3}")
    }
}

fn print_modules(catalog: &Catalog) {
    println!(
        "QUICKSURFACE course: {} lessons in {} modules\n",
        catalog.lessons().len(),
        catalog.modules().len()
    );
    println!(
        " #  {:<24} {:<40} {:>7} {:>7}",
        "id", "module", "lessons", "minutes"
    );
    for m in catalog.modules() {
        let count = catalog.lessons_in_module(&m.id).count();
        println!(
            "{:>2}  {:<24} {:<40} {:>7} {:>7}",
            m.order,
            m.id,
            m.title,
            count,
            catalog.module_minutes(&m.id)
        );
    }
    println!("\nLearning paths:");
    for p in catalog.paths() {
        println!(
            "  {:<10} {} ({} lessons)",
            p.id,
            p.title,
            catalog.lessons_in_path(&p.id).len()
        );
    }
}

fn list(
    catalog: &Catalog,
    module: Option<String>,
    status: Option<LessonStatus>,
    path: Option<String>,
    query: &str,
) -> ExitCode {
    if let Some(m) = &module {
        if catalog.module(m).is_none() {
            eprintln!("error: no module \"{m}\"; run `qs-trainer list` to see module ids");
            return ExitCode::FAILURE;
        }
    }
    if module.is_none() && status.is_none() && path.is_none() && query.is_empty() {
        print_modules(catalog);
        return ExitCode::SUCCESS;
    }
    let filter = Filter {
        module,
        status,
        ..Default::default()
    };
    let mut lessons: Vec<&Lesson> = catalog.search(query, &filter);
    if let Some(p) = &path {
        if catalog.path(p).is_none() {
            eprintln!("error: no learning path \"{p}\"");
            return ExitCode::FAILURE;
        }
        let in_path = catalog.lessons_in_path(p);
        if query.is_empty() {
            // Keep the path's own study order.
            lessons = in_path.into_iter().filter(|l| filter.matches(l)).collect();
        } else {
            lessons.retain(|l| in_path.iter().any(|x| x.slug == l.slug));
        }
    }
    for l in &lessons {
        let files = if !l.samples.is_empty() {
            "zip"
        } else if !l.builtin_example.is_empty() {
            "ex"
        } else {
            ""
        };
        println!(
            "{:<62} {:<22} {} min  {:<8} {:<3}  {}",
            l.slug,
            l.module,
            minutes(l.minutes),
            l.status.as_str(),
            files,
            l.title
        );
    }
    eprintln!("{} lessons", lessons.len());
    ExitCode::SUCCESS
}

fn show(catalog: &Catalog, slug: &str) -> ExitCode {
    let Some(l) = catalog.lesson(slug) else {
        let close = catalog.search(&slug.replace(['-', '_'], " "), &Filter::default());
        eprintln!("error: no lesson \"{slug}\"");
        if let Some(best) = close.first() {
            eprintln!("did you mean \"{}\"?", best.slug);
        }
        return ExitCode::FAILURE;
    };
    let module = catalog
        .module(&l.module)
        .map_or(l.module.as_str(), |m| m.title.as_str());
    println!("{}", l.title);
    println!("{}", "=".repeat(l.title.chars().count()));
    println!("Module:     {module}");
    if l.minutes > 0 {
        println!("Length:     about {} minutes", l.minutes);
    }
    println!("Difficulty: {}", l.difficulty.as_str());
    println!("Status:     {}", l.status.as_str());
    if !l.tools.is_empty() {
        println!("Tools:      {}", l.tools.join(", "));
    }
    println!("Official:   {}", l.official_url);
    if l.parts.is_empty() {
        println!("Video:      {}", l.video_url(None));
    } else {
        println!("Parts:");
        for (i, p) in l.parts.iter().enumerate() {
            println!(
                "  {}. {} https://www.youtube.com/watch?v={}",
                i + 1,
                p.title,
                p.youtube_id
            );
        }
    }
    if !l.summary.is_empty() {
        println!("\n{}", l.summary);
    }
    if !l.version_note.is_empty() {
        println!("\nVersion note: {}", l.version_note);
    }

    println!("\nBefore you start");
    if !l.builtin_example.is_empty() {
        println!("  Open the built-in example: {}", l.builtin_example);
    }
    for id in &l.samples {
        match catalog.sample(id) {
            Some(s) => println!("  Sample file {id}: {}", s.urls.join(" or ")),
            None => println!("  Sample file {id}: (not in samples.toml)"),
        }
    }
    if !l.has_files() {
        println!("  No sample file: use your own scan or the result of an earlier lesson.");
    }
    if !l.prereqs.is_empty() {
        let names: Vec<String> = l
            .prereqs
            .iter()
            .map(|p| {
                catalog
                    .lesson(p)
                    .map_or(p.clone(), |x| format!("{} ({p})", x.title))
            })
            .collect();
        println!("  Recommended first: {}", names.join(", "));
    }

    println!("\nSteps");
    if l.steps.is_empty() {
        println!("  The written steps for this lesson are not ready yet.");
        println!("  Watch the video and follow along: {}", l.video_url(None));
    }
    for (i, s) in l.steps.iter().enumerate() {
        println!("  {}. {}", i + 1, s.title);
        if !s.menu_path.is_empty() {
            println!("     Menu: {}", s.menu_path);
        }
        if !s.body.is_empty() {
            println!("     {}", s.body);
        }
        if !s.expect.is_empty() {
            println!("     You should see: {}", s.expect);
        }
        if !s.tip.is_empty() {
            println!("     Tip: {}", s.tip);
        }
        if !s.video_at.is_empty() {
            println!("     Video at {}: {}", s.video_at, l.step_video_url(s));
        }
    }

    if !l.quiz.is_empty() {
        println!("\nCheck yourself");
        for (i, q) in l.quiz.iter().enumerate() {
            println!("  {}. {}", i + 1, q.q);
            for (j, c) in q.choices.iter().enumerate() {
                println!("     {}) {c}", (b'a' + j as u8) as char);
            }
        }
    }

    let (prev, next) = catalog.neighbours(slug);
    println!();
    if let Some(p) = prev {
        println!("Previous: {} ({})", p.title, p.slug);
    }
    if let Some(n) = next {
        println!("Next:     {} ({})", n.title, n.slug);
    }
    ExitCode::SUCCESS
}

fn validate(catalog: &Catalog, strict: bool) -> ExitCode {
    let report = catalog.validate();
    for issue in &report.issues {
        eprintln!("{issue}");
    }
    let errors = report.errors().count();
    let warnings = report.warnings().count();
    let count = |s: LessonStatus| catalog.lessons().iter().filter(|l| l.status == s).count();
    println!(
        "{} modules, {} lessons ({} stub, {} draft, {} verified), {} samples: {errors} errors, {warnings} warnings",
        catalog.modules().len(),
        catalog.lessons().len(),
        count(LessonStatus::Stub),
        count(LessonStatus::Draft),
        count(LessonStatus::Verified),
        catalog.samples().len(),
    );
    if errors > 0 || (strict && warnings > 0) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
