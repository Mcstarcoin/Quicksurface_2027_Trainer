# Quicksurface 2027 Trainer

`qs-trainer` turns the official [QUICKSURFACE tutorials](https://www.quicksurface.com/?p=quicksurface8_tutorials) into a guided course: 146 lessons in 13 modules, one-click sample-file downloads, written step-by-step instructions and a game-style progress tracker.

> This is an unofficial learning aid and is not affiliated with QUICKSURFACE. Sample files and videos belong to their owners; the app links to and downloads them from the official sites at run time and never bundles them.

## Install on Windows

1. Open the [latest release](https://github.com/Mcstarcoin/Quicksurface_2027_Trainer/releases/latest).
2. Under **Assets**, download `qs-app-x86_64-pc-windows-msvc.msi`.
3. Run it. Windows may show "Windows protected your PC" because the installer is not code-signed yet: click **More info**, then **Run anyway**. Installing needs administrator rights.
4. Start **QS Trainer** from the Start menu or the desktop shortcut.

The installer puts `qs-trainer.exe` in `C:\Program Files\QS Trainer\bin` and adds that folder to `PATH`, so `qs-trainer list` and the other commands below also work in a new terminal. Uninstall it from **Settings > Apps** like any other program.

**Updating.** The trainer checks GitHub for a newer release when it starts (you can turn this off in Settings). When one is out, an **Update** button appears at the top right. Download the new `.msi` and run it; it replaces the old version and keeps your progress, notes and sample files, which live in `%APPDATA%\qs-trainer`.

## Using the trainer

| | |
| --- | --- |
| ![Home](crates/qs-gui/screenshots/home.png) | **Home** shows your level, XP, streak and the next lesson. Press **Continue** to pick up where you left off. |
| ![Course map](crates/qs-gui/screenshots/map.png) | **Course** lists the 13 modules. Choose a learning path (Beginner, Full course or Workshops) and open a module. |
| ![Lesson steps](crates/qs-gui/screenshots/lesson-steps.png) | A **lesson** has the video, the sample files and numbered steps. Tick each step as you do it in QUICKSURFACE, then take the short quiz. |
| ![Sample files](crates/qs-gui/screenshots/lesson-sample-file.png) | **Sample files** download from the official site when you open the lesson. **Open in QUICKSURFACE** starts the program with the file loaded (set the program path once in Settings). |
| ![Stats](crates/qs-gui/screenshots/stats.png) | **Stats** and **Badges** track time spent, lessons per module and your streak. |
| ![Settings](crates/qs-gui/screenshots/settings.png) | **Settings** holds the theme, the QUICKSURFACE path, the data folder, progress export and the update check. |

Keyboard: Ctrl+1 to Ctrl+5 switch screens, Ctrl+F searches, Ctrl+Right and Ctrl+Left move between lessons, Ctrl+Enter marks a lesson complete.

## Build from source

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
| `assets/`, `tools/make-icon` | App icon and the script that draws it |
| `dist-workspace.toml`, `crates/qs-app/wix` | Windows installer and release settings |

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

## Releasing

Releases are built by [dist](https://github.com/axodotdev/cargo-dist) (`dist-workspace.toml`, `.github/workflows/release.yml`). The first release targets Windows only.

1. Set the new `version` in the root `Cargo.toml` (`[workspace.package]`) and commit it to `main`.
2. Tag and push: `git tag v0.1.0 && git push origin v0.1.0`.
3. The **Release** workflow builds `qs-trainer.exe`, the `.msi` and a `.zip`, and publishes them as a GitHub release with checksums.

Every pull request also builds the installer; download it from the workflow run's **Artifacts** to try a change before it ships. The MSI layout (name, shortcuts, icon) is hand-edited in `crates/qs-app/wix/main.wxs`; keep `upgrade-guid` in `crates/qs-app/Cargo.toml` unchanged or upgrades will install side by side. The icon is drawn by `tools/make-icon/make_icon.py` into `assets/`; copy `assets/icon.ico` to `crates/qs-app/wix/Product.ico` after changing it. Run `dist plan` after changing the dist config, and `dist generate` after upgrading dist.

## Licence

MIT, see [LICENSE](LICENSE).
