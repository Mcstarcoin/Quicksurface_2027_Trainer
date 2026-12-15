# Quicksurface 2027 Trainer

`qs-trainer` turns the official [QUICKSURFACE tutorials](https://www.quicksurface.com/?p=quicksurface8_tutorials) into a guided course: 146 lessons in 13 modules, one-click sample-file downloads, written step-by-step instructions and a game-style progress tracker.

> This is an unofficial learning aid and is not affiliated with QUICKSURFACE. Sample files and videos belong to their owners; the app links to and downloads them from the official sites at run time and never bundles them.

## Status

Early development. Today the `qs-trainer` binary is a command-line tool for browsing and checking the course content. The desktop window, sample downloader and progress tracker are being built in parallel.

## Quick start

Install [Rust](https://rustup.rs) (stable), then:

```sh
cargo run -p qs-app --bin qs-trainer              # course overview: modules and paths
cargo run -p qs-app --bin qs-trainer -- list -m basics        # lessons in a module
cargo run -p qs-app --bin qs-trainer -- list fillet           # search
cargo run -p qs-app --bin qs-trainer -- list -p beginner      # a learning path
cargo run -p qs-app --bin qs-trainer -- show fit-surface      # one lesson
cargo run -p qs-app --bin qs-trainer -- validate              # check all content
```

Add `--content content` to read lessons from the folder on disk instead of the copy compiled into the binary.

## Repository layout

| Path | What it is |
| --- | --- |
| `crates/qs-catalog` | Course types (modules, lessons, steps, quizzes, samples), loading, validation and search |
| `crates/qs-app` | The `qs-trainer` binary |
| `content/modules.toml` | The 13 modules and 3 learning paths |
| `content/samples.toml` | Every sample ZIP with its download URLs |
| `content/lessons/<slug>.toml` | One file per lesson |
| `tools/gen-content` | Generates the lesson stubs from the captured site catalog |

## Writing a lesson

Each lesson starts as a stub (`status = "stub"`) with the title, module, length, video and sample files taken from the official site. To write it up, add steps and quiz questions, then set `status = "draft"`:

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

Aim for 4 to 12 steps and 2 to 3 questions, written in your own words. Run `qs-trainer --content content validate` before you commit. `verified` is for lessons tried step by step in QUICKSURFACE.

To pick up new tutorials from a fresh site capture, run `python3 tools/gen-content/gen_content.py <catalog.json>`. It only rewrites lessons that are still stubs.

## Development

`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` must pass; CI runs them on Windows, macOS and Linux.

## Licence

MIT, see [LICENSE](LICENSE).
