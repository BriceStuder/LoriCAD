//! The head of the Library tab: a list of the library's top folders (My
//! blocks first, for the blocks at the top) with how many blocks each holds,
//! then the folders inside the one chosen as chips, All first.

use eframe::egui;
use opendraft_content::library::BlockInfo;
use rust_i18n::t;

use super::{lists, LibraryRead, Remembered};

/// What a top folder is called in the list.
fn label(name: &str, count: usize) -> String {
    let name = if name.is_empty() {
        t!("My blocks").into_owned()
    } else {
        name.to_owned()
    };
    format!("{name} ({count})")
}

/// Draws the list and the chips; returns the blocks to show.
pub fn show(ui: &mut egui::Ui, kept: &mut Remembered, read: &LibraryRead) -> Vec<BlockInfo> {
    let shelves = lists::shelves(&read.blocks, &read.folders);
    let shelf = lists::shelf_or_top(&shelves, &kept.shelf);
    if shelf != kept.shelf {
        kept.shelf = shelf;
        kept.chip = None;
    }
    let count = shelves
        .iter()
        .find(|(name, _)| *name == kept.shelf)
        .map_or(0, |(_, n)| *n);
    egui::ComboBox::from_id_salt("blocks_palette_shelf")
        .width(ui.available_width() - 8.0)
        .selected_text(label(&kept.shelf, count))
        .show_ui(ui, |ui| {
            for (name, n) in &shelves {
                let chosen = *name == kept.shelf;
                if ui.selectable_label(chosen, label(name, *n)).clicked() && !chosen {
                    kept.shelf = name.clone();
                    kept.chip = None;
                }
            }
        });
    let chips = lists::chips(&read.folders, &kept.shelf);
    if kept
        .chip
        .as_ref()
        .is_some_and(|c| !chips.iter().any(|x| x.eq_ignore_ascii_case(c)))
    {
        kept.chip = None;
    }
    if !chips.is_empty() {
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(kept.chip.is_none(), t!("All"))
                .clicked()
            {
                kept.chip = None;
            }
            for chip in &chips {
                let on = kept.chip.as_deref() == Some(chip.as_str());
                if ui.selectable_label(on, chip).clicked() {
                    kept.chip = Some(chip.clone());
                }
            }
        });
    }
    ui.add_space(4.0);
    lists::on_shelf(&read.blocks, &kept.shelf, kept.chip.as_deref())
}
