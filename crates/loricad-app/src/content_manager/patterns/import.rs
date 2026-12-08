//! Importing hatch patterns from a `.pat` file: the file's patterns to tick,
//! their unit, the folder they go to, and what to do with a name the library
//! has. A built-in name is shown but cannot be ticked: the built-in pattern
//! is used for it.

use eframe::egui;
use loricad_content::blocks_payload::folder;
use loricad_core::hatch::{is_built_in, PatternCatalog, PatternDef};

use super::super::import::ImportTaken;
use super::super::{Env, Place, Window};
use super::{PatternAction, PatternPlace};
use crate::content_library::now;
use loricad_ui::i18n::tr;
use rust_i18n::t;

/// A `.pat` file read, and what the user has ticked of it.
pub struct PatternDraft {
    file: String,
    patterns: Vec<(PatternDef, bool)>,
    /// The file's sizes are millimetres.
    metric: bool,
    pub(super) folder: String,
    taken: ImportTaken,
}

/// Whether a `.pat` file of this name holds millimetre sizes, as AutoCAD's
/// `acadiso.pat` does: its name says ISO.
pub fn metric_by_name(file: &str) -> bool {
    file.to_lowercase().contains("iso")
}

impl Window {
    /// Starts an import of the patterns of `text`, read from `file`. Says so in
    /// the status line instead when it has none.
    pub fn start_pattern_import(&mut self, file: &str, text: &str) {
        let patterns: Vec<(PatternDef, bool)> = PatternCatalog::parse(text)
            .patterns
            .into_iter()
            .map(|p| {
                let new = !is_built_in(&p.name);
                (p, new)
            })
            .collect();
        if patterns.is_empty() {
            self.status = t!("%{file} has no hatch patterns.", file = file).into_owned();
            return;
        }
        let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        let folder = folder::check_segment(stem)
            .map_or_else(|_| t!("Imported").into_owned(), |()| stem.to_owned());
        self.patterns.import = Some(PatternDraft {
            file: file.to_owned(),
            patterns,
            metric: metric_by_name(file),
            folder,
            taken: ImportTaken::default(),
        });
        self.open_on(Place::Patterns(PatternPlace::Mine(String::new())));
    }

    /// The import panel, in place of the contents.
    pub(super) fn pattern_import_panel(
        &mut self,
        ui: &mut egui::Ui,
        actions: &mut Vec<PatternAction>,
    ) {
        let Some(draft) = &mut self.patterns.import else {
            return;
        };
        ui.strong(t!("Import hatch patterns from %{file}", file = draft.file));
        ui.horizontal(|ui| {
            if ui.small_button(t!("Select all")).clicked() {
                for (p, on) in &mut draft.patterns {
                    *on = !is_built_in(&p.name);
                }
            }
            if ui.small_button(t!("Select none")).clicked() {
                draft.patterns.iter_mut().for_each(|(_, on)| *on = false);
            }
            let ticked = draft.patterns.iter().filter(|(_, on)| *on).count();
            ui.weak(t!(
                "%{ticked} of %{count} ticked",
                ticked = ticked,
                count = draft.patterns.len()
            ));
        });
        egui::ScrollArea::vertical()
            .max_height(220.0)
            .show(ui, |ui| {
                for (p, on) in &mut draft.patterns {
                    let label = if p.description.is_empty() {
                        p.name.clone()
                    } else {
                        format!("{} ({})", p.name, p.description)
                    };
                    if is_built_in(&p.name) {
                        let note = t!("%{name}: built in, left out", name = p.name);
                        ui.add_enabled(false, egui::Checkbox::new(&mut false, note));
                    } else {
                        ui.checkbox(on, label);
                    }
                }
            });
        ui.separator();
        let problem = folder::check_path(
            draft.folder.trim().trim_matches('/'),
            folder::MAX_LIBRARY_DEPTH,
        )
        .err();
        ui.horizontal(|ui| {
            ui.label(t!("Sizes in"));
            ui.radio_value(&mut draft.metric, true, t!("millimetres"));
            ui.radio_value(&mut draft.metric, false, t!("inches"));
        });
        ui.horizontal(|ui| {
            ui.label(t!("Into folder"));
            ui.add(egui::TextEdit::singleline(&mut draft.folder).desired_width(220.0));
            if let Some(problem) = &problem {
                ui.colored_label(egui::Color32::LIGHT_RED, problem.to_string());
            }
        });
        ui.horizontal(|ui| {
            ui.label(t!("A name the library has"));
            egui::ComboBox::from_id_salt("cm_pattern_import_taken")
                .selected_text(tr(draft.taken.label()))
                .show_ui(ui, |ui| {
                    for choice in ImportTaken::ALL {
                        ui.selectable_value(&mut draft.taken, choice, tr(choice.label()));
                    }
                });
        });
        let ticked = draft.patterns.iter().any(|(_, on)| *on);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(ticked && problem.is_none(), egui::Button::new(t!("Import")))
                .clicked()
            {
                actions.push(PatternAction::RunImport);
            }
            if ui.button(t!("Cancel")).clicked() {
                actions.push(PatternAction::CancelImport);
            }
        });
    }

    /// Imports what is ticked. On a failure the draft stays, to try again.
    pub(super) fn run_pattern_import(&mut self, env: &Env) {
        let Some(draft) = self.patterns.import.take() else {
            return;
        };
        let chosen: Vec<PatternDef> = draft
            .patterns
            .iter()
            .filter(|(_, on)| *on)
            .map(|(p, _)| p.clone())
            .collect();
        if chosen.is_empty() {
            self.status = t!("Tick the patterns to import.").into_owned();
            self.patterns.import = Some(draft);
            return;
        }
        let folder = draft.folder.trim().trim_matches('/').to_owned();
        let result = env.library.with(|lib| {
            lib.add_patterns(&chosen, &folder, draft.metric, draft.taken.policy(), now())
        });
        match result {
            Ok(Ok(report)) => {
                let into = if folder.is_empty() {
                    t!("My patterns").into_owned()
                } else {
                    folder.clone()
                };
                let mut said = t!(
                    "Imported %{count} patterns into %{into}.",
                    count = report.added.len(),
                    into = into
                )
                .into_owned();
                if !report.skipped.is_empty() {
                    let skipped: Vec<String> = report
                        .skipped
                        .iter()
                        .map(|(name, why)| format!("{name} ({why})"))
                        .collect();
                    said.push(' ');
                    said.push_str(&t!("Not imported: %{names}.", names = skipped.join(", ")));
                }
                self.status = said;
                self.go(Place::Patterns(PatternPlace::Mine(folder)));
            }
            Ok(Err(error)) | Err(error) => {
                self.status = error.to_string();
                self.patterns.import = Some(draft);
            }
        }
    }
}

#[cfg(test)]
pub(super) fn draft_names(win: &Window) -> Vec<(String, bool)> {
    win.patterns
        .import
        .as_ref()
        .map(|d| {
            d.patterns
                .iter()
                .map(|(p, on)| (p.name.clone(), *on))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
pub(super) fn draft_metric(win: &Window) -> Option<bool> {
    win.patterns.import.as_ref().map(|d| d.metric)
}
