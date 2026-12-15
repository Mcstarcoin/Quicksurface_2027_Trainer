use egui::{RichText, Ui};

use crate::actions::{detect_quicksurface, OsAction};
use crate::app::{ThemeChoice, TrainerApp, SHORTCUTS};
use crate::update::{self, UpdateStatus};
use crate::widgets;

pub fn show(app: &mut TrainerApp, ui: &mut Ui) {
    ui.add_space(8.0);
    ui.heading(RichText::new("Settings").size(24.0).strong());
    ui.add_space(8.0);

    widgets::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("Look").strong());
        ui.horizontal(|ui| {
            ui.label("Theme");
            ui.selectable_value(&mut app.settings.theme, ThemeChoice::System, "System");
            ui.selectable_value(&mut app.settings.theme, ThemeChoice::Light, "Light");
            ui.selectable_value(&mut app.settings.theme, ThemeChoice::Dark, "Dark");
        });
        ui.checkbox(
            &mut app.settings.celebrations,
            "Confetti and celebration effects",
        );
    });

    ui.add_space(8.0);
    widgets::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("QUICKSURFACE").strong());
        ui.horizontal(|ui| {
            ui.label("Program");
            ui.add(
                egui::TextEdit::singleline(&mut app.settings.quicksurface_exe)
                    .hint_text(r"C:\Program Files\QUICKSURFACE 2027\QuickSurface.exe")
                    .desired_width(380.0),
            );
            if ui.button("Detect").clicked() {
                match detect_quicksurface() {
                    Some(p) => {
                        app.settings.quicksurface_exe = p.display().to_string();
                        app.flash("Found QUICKSURFACE.", true);
                    }
                    None => app.flash(
                        "Could not find QUICKSURFACE. Paste the path to its program file.",
                        false,
                    ),
                }
            }
        });
        ui.label(
            RichText::new("Used by “Open in QUICKSURFACE” on lessons with sample files.")
                .small()
                .weak(),
        );
    });

    ui.add_space(8.0);
    widgets::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("Sample files").strong());
        ui.checkbox(
            &mut app.settings.auto_download,
            "Download a lesson's sample files when I open it",
        );
        ui.horizontal(|ui| {
            ui.label("Data folder");
            ui.add(
                egui::TextEdit::singleline(&mut app.settings.data_dir)
                    .hint_text(app.data_dir.display().to_string())
                    .desired_width(380.0),
            );
            if ui.button("📂 Open").clicked() {
                let dir = app.data_dir.clone();
                app.os(OsAction::OpenFolder(dir));
            }
        });
        ui.label(
            RichText::new(
                "Progress, notes and samples live here. A new folder takes effect after a restart.",
            )
            .small()
            .weak(),
        );
    });

    ui.add_space(8.0);
    widgets::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("Move progress to another computer").strong());
        ui.horizontal(|ui| {
            if ui
                .button("Export")
                .on_hover_text("Write progress-export.json in the data folder")
                .clicked()
            {
                let json = app.progress.export_json();
                let path = app.data_dir.join("progress-export.json");
                let res = std::fs::create_dir_all(&app.data_dir)
                    .and_then(|_| std::fs::write(&path, &json));
                match res {
                    Ok(()) => app.flash(format!("Exported to {}", path.display()), true),
                    Err(e) => app.flash(format!("Export failed: {e}"), false),
                }
                app.ui.transfer_text = json;
            }
            if ui.button("Import from box below").clicked() {
                let text = app.ui.transfer_text.clone();
                match app.progress.import_json(&text) {
                    Ok(rewards) => {
                        if let Err(e) = app.progress.save() {
                            app.flash(format!("Imported, but saving failed: {e}"), false);
                        } else {
                            app.flash("Progress imported and merged.", true);
                        }
                        app.celebrate.handle(&rewards);
                        app.refresh_summary();
                    }
                    Err(e) => app.flash(format!("Import failed: {e}"), false),
                }
            }
        });
        ui.add(
            egui::TextEdit::multiline(&mut app.ui.transfer_text)
                .hint_text("Paste exported progress JSON here")
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .code_editor(),
        );
    });

    ui.add_space(8.0);
    widgets::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("Version and updates").strong());
        ui.horizontal(|ui| {
            ui.label(format!("You have version {}.", update::CURRENT));
            let checking = app.updates.status == UpdateStatus::Checking;
            if ui
                .add_enabled(!checking, egui::Button::new("Check now"))
                .clicked()
            {
                app.updates.start();
            }
            match app.updates.status.clone() {
                UpdateStatus::Idle => {}
                UpdateStatus::Checking => {
                    ui.spinner();
                    ui.label("Checking…");
                }
                UpdateStatus::UpToDate => {
                    ui.colored_label(widgets::GOOD, "✔ This is the latest version.");
                }
                UpdateStatus::Available { version, url } => {
                    ui.colored_label(widgets::GOOD, format!("Version {version} is out."));
                    if ui.button("⬇ Get the installer").clicked() {
                        app.os(OsAction::OpenUrl(url));
                    }
                }
                UpdateStatus::Failed(why) => {
                    ui.label(RichText::new(format!("Could not check: {why}")).weak());
                }
            }
        });
        ui.checkbox(
            &mut app.settings.check_updates,
            "Check for a new version when the trainer starts",
        );
        ui.label(
            RichText::new(
                "Updating: download the new .msi and run it. Your progress and notes are kept.",
            )
            .small()
            .weak(),
        );
        if ui.link("All releases and release notes").clicked() {
            app.os(OsAction::OpenUrl(
                "https://github.com/Mcstarcoin/Quicksurface_2027_Trainer/releases".into(),
            ));
        }
    });

    ui.add_space(8.0);
    widgets::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("Keyboard").strong());
        egui::Grid::new("shortcuts").num_columns(2).show(ui, |ui| {
            for (k, what) in SHORTCUTS {
                ui.label(RichText::new(*k).monospace());
                ui.label(*what);
                ui.end_row();
            }
        });
    });

    ui.add_space(8.0);
    ui.label(
        RichText::new(format!(
            "qs-trainer {} · Unofficial learning aid, not affiliated with or endorsed by QUICKSURFACE. \
             Videos and sample files are downloaded from the official site and stay theirs.",
            env!("CARGO_PKG_VERSION")
        ))
        .small()
        .weak(),
    );
}
