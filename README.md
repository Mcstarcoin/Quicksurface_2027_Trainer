# Quicksurface 2027 Trainer

A guided course for [QUICKSURFACE](https://www.quicksurface.com/?p=quicksurface8_tutorials), written in Rust. It turns the official video tutorials into 146 lessons in 13 modules, with written step-by-step instructions, quizzes, one-command sample-file downloads and a game-style progress tracker (XP, levels, streaks and badges).

> Unofficial learning aid, not affiliated with QUICKSURFACE. Videos and sample files belong to their owners. The trainer downloads them from the official sites when you need them and never bundles them.

## Status

Early development. `qs-trainer` is a command-line tool today. The desktop window and the Windows installer are in review.

## Quick start

Install [Rust](https://rustup.rs) (stable), then run from the repository folder:

```sh
cargo run -p qs-app --bin qs-trainer -- --help
```

The examples below use `qs-trainer` for short; with Cargo, put `cargo run -p qs-app --bin qs-trainer --` in front.

| Command | What it does |
| --- | --- |
| `qs-trainer` | Course overview: modules and learning paths |
| `qs-trainer list -m basics` | Lessons in one module |
| `qs-trainer list -p beginner` | Lessons in a learning path (`beginner`, `full`, `workshops`) |
| `qs-trainer list fillet` | Search titles, tools and summaries |
| `qs-trainer show fit-surface` | One lesson with its files, steps and quiz |
| `qs-trainer download basics` | Download sample files for `all`, a module, a lesson or a sample |
| `qs-trainer progress` | Your level, XP, streak and badges |
| `qs-trainer progress complete fit-surface` | Mark a lesson as finished |
| `qs-trainer progress export progress.json` | Save progress to move it to another computer (`import` merges it back) |
| `qs-trainer validate` | Check all lesson content |

Sample files and progress live in your OS data folder (`%APPDATA%\qs-trainer\data` on Windows). Pass `--data-dir DIR` to `download` or `progress` to use another folder.

## Repository layout

| Path | What it is |
| --- | --- |
| `crates/qs-app` | The `qs-trainer` binary |
| `crates/qs-catalog` | Course model: modules, lessons, steps, quizzes, samples; loading, validation and search |
| `crates/qs-fetch` | Sample downloader: mirrors, resume, checksums, unzip |
| `crates/qs-progress` | Progress tracker: XP, levels, streaks, badges (`badges.toml`) and stats |
| `content/modules.toml` | The 13 modules and 3 learning paths |
| `content/samples.toml` | Every sample ZIP with its download URLs and checksum |
| `content/lessons/<slug>.toml` | One file per lesson |
| `tools/gen-content` | Makes lesson stubs from a captured site catalog |
| `tools/sync-catalog` | Crawls the tutorials site and reports what changed |

## Writing a lesson

A new lesson starts as a stub (`status = "stub"`) holding the title, module, length, video and sample files from the official site. To write it up, add steps and quiz questions in your own words, then set `status = "draft"`:

```toml
status = "draft"
tools = ["Fit Surface", "Mesh Selection"]

[[steps]]
title = "Select the region"
body = "Paint over the flat top face."
menu_path = "Mesh > Selection > Brush"
expect = "The selected triangles turn red."
tip = "Hold Shift to erase."
video_at = "01:42"

[[quiz]]
q = "Which tool selects mesh regions?"
choices = ["Brush", "Extrude", "Fillet"]
answer = 0
```

Aim for 4 to 12 steps and 2 to 3 questions. Use `verified` only for lessons tried step by step in QUICKSURFACE. Check your work with `qs-trainer --content content validate`; `--content` reads lessons from disk instead of the copy built into the binary.

**Keeping up with the site.** On a computer that can reach quicksurface.com, `cargo run -p sync-catalog -- --content content --out sync-report.md` lists new and changed tutorials. `python3 tools/gen-content/gen_content.py <catalog.json>` adds stubs for new ones and never overwrites lessons that are already written.

## Development

These must pass before you merge; CI runs them on Windows, macOS and Linux:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Licence

MIT, see [LICENSE](LICENSE).
