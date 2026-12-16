# Quicksurface 2027 Trainer

A guided course for [QUICKSURFACE](https://www.quicksurface.com/?p=quicksurface8_tutorials), written in Rust. It turns the 146 official video tutorials into 57 richer lessons in 13 modules (29 course lessons and 28 projects), with written step-by-step instructions, quizzes, one-command sample-file downloads and a game-style progress tracker (XP, levels, streaks and badges).

> Unofficial learning aid, not affiliated with QUICKSURFACE. Videos and sample files belong to their owners. The trainer downloads them from the official sites when you need them and never bundles them.

## Install on Windows

**[⬇ Download QS-Trainer-Setup.msi](https://github.com/Mcstarcoin/Quicksurface_2027_Trainer/raw/main/installer/QS-Trainer-Setup.msi)** (version 0.3.0, Windows 10 or 11, [what's new](CHANGELOG.md))

1. Click the link above. The installer saves to your Downloads folder.
2. Double-click `QS-Trainer-Setup.msi`.
3. If Windows says **"Windows protected your PC"**, click **More info**, then **Run anyway**. This appears because the installer is not code-signed yet.
4. Click **Next**, then **Install**, and **Yes** when Windows asks for permission.
5. Open **QS Trainer** from the Start menu or the desktop icon.

That's it. No other software is needed apart from QUICKSURFACE itself. More detail, including how to update and uninstall, is in [installer/README.md](installer/README.md).

**Updating.** When a new version is out, QS Trainer shows an **Update** button in the top-right corner. Download the installer again and run it. Your progress, notes and sample files are kept (they live in `%APPDATA%\qs-trainer`).

## Using the trainer

| | |
| --- | --- |
| ![Home](crates/qs-gui/screenshots/home.png) | **Home** shows your level, today's XP goal, your streak and the next lesson, plus the rewards coming up. Press **Continue** to pick up where you left off. |
| ![Course map](crates/qs-gui/screenshots/map.png) | **Course** lists the 13 modules. Choose a learning path (Beginner, Full course or Workshops) and open a module. |
| ![Lesson steps](crates/qs-gui/screenshots/lesson-steps.png) | A **lesson** has the video, the sample files and its steps. The **Guided** view shows one step at a time: do it in QUICKSURFACE, press **Done, next step** (or Enter), then pass the quiz checkpoint and cross the finish line. Prefer a list? Switch to **Checklist**. |
| ![Sample files](crates/qs-gui/screenshots/lesson-sample-file.png) | **Sample files** download from the official site when you open the lesson. **Open in QUICKSURFACE** starts the program with the file loaded (set the program path once in Settings). |
| ![Celebration](crates/qs-gui/screenshots/celebration.png) | **Rewards**: XP for every step, combos for ticking steps back to back, a +30 XP bonus for reaching 100 XP in a day, a +25 XP bonus and ★★★ for a flawless lesson, badges, and new accent colours as you level up. Each has its own little sound. |
| ![Stats](crates/qs-gui/screenshots/stats.png) | **Stats** and **Badges** track time spent, lessons per module, your streak and the reward track. |
| ![Settings](crates/qs-gui/screenshots/settings.png) | **Settings** holds the look (dark chalkboard or light paper theme, accent colour, text size), sound and volume, the QUICKSURFACE path, the data folder, progress export and the update check. |

**Text size on high-DPI monitors:** the trainer follows Windows' display scaling, and you can make everything bigger or smaller on top of that with **A−** / **A+** in the top bar, Ctrl + / Ctrl − / Ctrl+0, or Ctrl + mouse wheel. The size is remembered.

Keyboard: Ctrl+1 to Ctrl+5 switch screens, Ctrl+F searches, Ctrl+Right and Ctrl+Left move between lessons, Enter moves on in a guided lesson, Ctrl+Enter marks a lesson complete.

The look follows the colour palette of the Manim animation library used for the 3Blue1Brown videos. Headings use CMU Serif (Computer Modern), under the SIL Open Font License: see [crates/qs-gui/assets/fonts/OFL-CMU.txt](crates/qs-gui/assets/fonts/OFL-CMU.txt). Sound effects are generated in code; there are no audio files.

## Command line

Every feature also works from a terminal. With no command, `qs-trainer` opens the window (or prints the course overview when there is no display).

| Command | What it does |
| --- | --- |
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

## Build from source

Install [Rust](https://rustup.rs) (stable), then run from the repository folder:

```sh
cargo run -p qs-app --bin qs-trainer              # open the window
cargo run -p qs-app --bin qs-trainer -- --help    # list the commands
```

### Test builds

Every pull request builds the installer. Open the PR's **Release** workflow run and download `artifacts-build-local-x86_64-pc-windows-msvc` under **Artifacts**.

### Build the installer yourself

On Windows you need [Rust](https://rustup.rs) with the Visual Studio C++ build tools that rustup offers to install, and the [WiX Toolset 3.14](https://github.com/wixtoolset/wix3/releases) (`wix314.exe`). Then, in the repository folder:

```powershell
cargo install cargo-dist --locked
dist build --artifacts=local --target x86_64-pc-windows-msvc
```

The installer is written to `target\distrib\qs-app-x86_64-pc-windows-msvc.msi`. To run the app without installing it, `cargo build --release -p qs-app` builds `target\release\qs-trainer.exe`.

## Repository layout

| Path | What it is |
| --- | --- |
| `crates/qs-app` | The `qs-trainer` binary: window launcher and command line |
| `crates/qs-gui` | The desktop window (egui) and lesson player |
| `crates/qs-catalog` | Course model: modules, lessons, steps, quizzes, samples; loading, validation and search |
| `crates/qs-fetch` | Sample downloader: mirrors, resume, checksums, unzip |
| `crates/qs-progress` | Progress tracker: XP, levels, streaks, badges (`badges.toml`) and stats |
| `content/modules.toml` | The 13 modules and 3 learning paths |
| `content/samples.toml` | Every sample ZIP with its download URLs and checksum |
| `content/lessons/<slug>.toml` | One file per lesson; a lesson can combine several tutorials as parts |
| `tools/gen-content` | Makes lesson stubs from a captured site catalog |
| `tools/sync-catalog` | Crawls the tutorials site and reports what changed |
| `assets/`, `tools/make-icon` | App icon and the script that draws it |
| `installer/` | The current Windows installer (`QS-Trainer-Setup.msi`), updated automatically after each release |
| `dist-workspace.toml`, `crates/qs-app/wix` | Windows installer and release settings |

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

**Combining tutorials.** A lesson can cover several official tutorials. List each video as a `[[parts]]` entry (`title`, `youtube_id`, `official_url`, `minutes`) and give each step `part = <index>` (from 0) so its video button opens the right video. Put the old lesson slugs in `replaces = [...]`: learners who finished one of them keep it as done.

Aim for 4 to 12 steps per tutorial and 2 to 3 questions. Use `verified` only for lessons tried step by step in QUICKSURFACE. Check your work with `qs-trainer --content content validate`; `--content` reads lessons from disk instead of the copy built into the binary.

**Keeping up with the site.** On a computer that can reach quicksurface.com, `cargo run -p sync-catalog -- --content content --out sync-report.md` lists new and changed tutorials. `python3 tools/gen-content/gen_content.py <catalog.json>` adds stubs for new ones and never overwrites lessons that are already written.

## Development

These must pass before you merge; CI runs them on Windows, macOS and Linux:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Releasing

Releases are built by [dist](https://github.com/axodotdev/cargo-dist) (`dist-workspace.toml`, `.github/workflows/release.yml`). The first release targets Windows only.

1. Set the new `version` in the root `Cargo.toml` (`[workspace.package]`) and commit it to `main`.
2. Tag and push: `git tag v0.1.0 && git push origin v0.1.0`.
3. The **Release** workflow builds `qs-trainer.exe`, the `.msi` and a `.zip`, and publishes them as a GitHub release with checksums.
4. The **Update installer on main** workflow then copies the new `.msi` to `installer/QS-Trainer-Setup.msi` on `main`, so the download link above always gets the latest version. To redo it by hand, run that workflow from the Actions tab with the tag.

Every pull request also builds the installer; download it from the workflow run's **Artifacts** to try a change before it ships. The MSI layout (name, shortcuts, icon) is hand-edited in `crates/qs-app/wix/main.wxs`; keep `upgrade-guid` in `crates/qs-app/Cargo.toml` unchanged or upgrades will install side by side. The icon is drawn by `tools/make-icon/make_icon.py` into `assets/`; copy `assets/icon.ico` to `crates/qs-app/wix/Product.ico` after changing it. Run `dist plan` after changing the dist config, and `dist generate` after upgrading dist.

## Licence

MIT, see [LICENSE](LICENSE).
