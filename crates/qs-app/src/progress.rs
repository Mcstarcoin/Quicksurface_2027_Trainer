//! `qs-trainer progress`: the progress tracker on the command line.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use qs_catalog::Catalog;
use qs_progress::{CourseInfo, Event, ProgressStore, Reward};

#[derive(Subcommand)]
pub enum Action {
    /// Show per-module progress and study stats as well.
    Stats,
    /// Mark a lesson as finished.
    Complete {
        /// The lesson slug, as shown by `list`.
        slug: String,
    },
    /// Tick a step of a lesson (steps start at 1).
    Step { slug: String, step: u32 },
    /// Save your progress to a file, to move it to another computer.
    Export { file: PathBuf },
    /// Merge progress saved on another computer into this one.
    Import { file: PathBuf },
}

pub fn run(catalog: &Catalog, data_dir: Option<&Path>, action: Option<Action>) -> ExitCode {
    let course = CourseInfo::from_catalog(catalog);
    let opened = match data_dir {
        Some(dir) => ProgressStore::open_in(dir, course),
        None => ProgressStore::open(course),
    };
    let mut store = match opened {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let result = match action {
        None => {
            print!("{}", store.summary());
            Ok(())
        }
        Some(Action::Stats) => {
            print!("{}", store.summary());
            print_stats(&store);
            Ok(())
        }
        Some(Action::Complete { slug }) => {
            if catalog.lesson(&slug).is_none() {
                eprintln!("error: no lesson \"{slug}\"; run `qs-trainer list` to see slugs");
                return ExitCode::FAILURE;
            }
            store
                .record(Event::LessonCompleted { lesson: slug })
                .map(|r| celebrate(catalog, &r))
        }
        Some(Action::Step { slug, step }) => {
            let Some(lesson) = catalog.lesson(&slug) else {
                eprintln!("error: no lesson \"{slug}\"");
                return ExitCode::FAILURE;
            };
            if step == 0 || (!lesson.steps.is_empty() && step as usize > lesson.steps.len()) {
                eprintln!("error: \"{slug}\" has steps 1 to {}", lesson.steps.len());
                return ExitCode::FAILURE;
            }
            store
                .record(Event::StepChecked {
                    lesson: slug,
                    step: step - 1,
                })
                .map(|r| celebrate(catalog, &r))
        }
        Some(Action::Export { file }) => store.export_to(&file).map(|()| {
            println!("Saved your progress to {}", file.display());
        }),
        Some(Action::Import { file }) => store.import_from(&file).map(|r| {
            println!("Merged progress from {}", file.display());
            celebrate(catalog, &r);
        }),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn celebrate(catalog: &Catalog, rewards: &[Reward]) {
    let title = |slug: &str| {
        catalog
            .lesson(slug)
            .map_or(slug.to_string(), |l| l.title.clone())
    };
    let xp: u64 = rewards
        .iter()
        .map(|r| match r {
            Reward::XpGained { amount, .. } => *amount,
            _ => 0,
        })
        .sum();
    if xp > 0 {
        println!("+{xp} XP");
    }
    for r in rewards {
        match r {
            Reward::XpGained { .. } => {}
            Reward::LessonCompleted { lesson } => println!("✅ Finished: {}", title(lesson)),
            Reward::ModuleCompleted { title, .. } => println!("🎉 Module complete: {title}"),
            Reward::StreakExtended { days, .. } => println!("🔥 Streak: {days} day(s)"),
            Reward::StreakFreezeUsed { day } => println!("❄️  A streak freeze covered {day}"),
            Reward::StreakReset { previous } => {
                println!("🧊 Your {previous}-day streak ended. A new one starts today!")
            }
            Reward::LevelUp { level, title } => println!("⬆️  Level up! Level {level}: {title}"),
            Reward::BadgeEarned {
                icon,
                name,
                description,
                ..
            } => {
                println!("🏅 New badge: {icon} {name}: {description}")
            }
        }
    }
    if rewards.is_empty() {
        println!("Already recorded.");
    }
}

fn print_stats(store: &ProgressStore) {
    let st = store.stats();
    println!("\nModules");
    for m in &st.modules {
        let filled = (m.percent() as usize) / 10;
        println!(
            "  {:<38} [{}{}] {:>3}/{:<3}",
            m.title,
            "■".repeat(filled),
            "·".repeat(10 - filled),
            m.done,
            m.total
        );
    }
    println!("\nStudy");
    println!("  Video minutes finished: {}", st.video_minutes_done);
    println!("  Minutes in the trainer: {}", st.minutes_studied);
    println!(
        "  Quiz answers right:     {}/{}",
        st.quiz_correct, st.quiz_answered
    );
    println!("  Study days:             {}", st.study_days.len());
    if let Some(path) = store.path() {
        println!("\nProgress file: {}", path.display());
    }
}
