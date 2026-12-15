# qs-gui

The `qs-trainer` desktop window (egui/eframe). `qs-trainer` with no subcommand opens it; `cargo run -p qs-gui` does too.

| Part | File |
| --- | --- |
| Seam to the engines (types and traits) | `src/backend.rs` |
| Lesson content from `qs-catalog` | `src/catalog.rs` |
| Progress from `qs-progress` | `src/progress.rs` |
| Downloads (stub until `qs-fetch` lands) | `src/stub/fetch.rs` |
| Screens: home, course map, module, lesson player, stats, badges, settings | `src/screens/` |
| Confetti, toasts, level-up and badge cards | `src/celebrate.rs` |
| Open browser / YouTube at a timestamp / folders / QUICKSURFACE | `src/actions.rs` |

Data (progress, notes, samples) lives in the `qs-progress` data folder, or the folder set in Settings.

Environment switches for demos and screenshots:

- `QS_GUI_DEMO=1` gives *Get started - Lesson 1* placeholder steps and a quiz (until WS5 writes real ones).
- `QS_GUI_START=home|map|stats|badges|settings|module:<id>|lesson:<slug>` opens a screen.
- `QS_GUI_CELEBRATE=1` shows a level-up card with confetti.

Screenshots are in `screenshots/`.
