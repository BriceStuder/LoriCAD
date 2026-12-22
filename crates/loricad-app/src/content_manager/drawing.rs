//! What the window offers on a block of the open drawing ("This drawing").

use eframe::egui;
use loricad_core::BlockId;

use super::actions::{Action, Taken};
use super::block_menu::{batch_action, is_favourite};
use super::contents::{tile, Picture};
use super::list::{empty_state, list_header, list_row, list_widths};
use super::picks::{batch_buttons, opened, Choice};
use super::snapshot::{DrawingBlock, Snapshot};
use super::unit_menu::{common_unit, unit_submenu};
use super::{Editing, Env, Selected, View, Window};
use crate::block_export::Exported;
use loricad_ui::{key, Theme};
use rust_i18n::t;

/// Click to choose (with Ctrl or Shift, several), double-click to insert,
/// right-click for the menu.
fn interactions(
    response: &egui::Response,
    block: &DrawingBlock,
    snap: &Snapshot,
    choice: &Choice<Selected>,
    actions: &mut Vec<Action>,
) {
    let item = Selected::Drawing(block.name.clone());
    if let Some((lead, picks)) = choice.touched(response, &item) {
        actions.push(Action::Pick(lead.unwrap_or_default(), picks));
    }
    if opened(response) {
        actions.push(Action::InsertDrawing(block.name.clone()));
    }
    response.context_menu(|ui| {
        let chosen = choice.with(&item);
        let blocks = snap.drawing_blocks(&chosen);
        if chosen.len() < 2 {
            drawing_menu(ui, block.id, &block.name, actions);
        } else if let Some(what) = batch_buttons(ui, &chosen, |c| is_favourite(snap, c)) {
            actions.push(batch_action(what));
            ui.close();
        }
        if let Some(unit) = unit_submenu(ui, common_unit(blocks.iter().map(|b| b.unit))) {
            let ids = blocks.iter().map(|b| b.id).collect();
            actions.push(Action::SetDrawingBlockUnits(ids, unit));
            ui.close();
        }
    });
}

/// The right-click menu of a block of the drawing.
fn drawing_menu(ui: &mut egui::Ui, id: BlockId, name: &str, actions: &mut Vec<Action>) {
    if ui.button(t!("Insert")).clicked() {
        actions.push(Action::InsertDrawing(name.to_owned()));
        ui.close();
    }
    if ui.button(t!("Add to library")).clicked() {
        actions.push(Action::AddFromDrawing(name.to_owned(), Taken::Cancel));
        ui.close();
    }
    if ui.button(t!("Rename")).clicked() {
        actions.extend(rename(id, name));
        ui.close();
    }
    if ui.button(t!("Export...")).clicked() {
        actions.push(Action::Export(Exported::Drawing(name.to_owned())));
        ui.close();
    }
}

/// Choose the block and open the name bar on its name.
pub(super) fn rename(id: BlockId, name: &str) -> [Action; 2] {
    [
        Action::Select(Selected::Drawing(name.to_owned())),
        Action::Edit(Some(Editing::RenameDrawingBlock {
            id,
            text: name.to_owned(),
        })),
    ]
}

impl Window {
    pub(super) fn drawing_items(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        env: &Env,
        snap: &Snapshot,
        actions: &mut Vec<Action>,
    ) {
        if snap.drawing.is_empty() {
            let plain = key!("This drawing has no blocks. Make one with BLOCK.");
            empty_state(ui, theme, snap.narrowed, plain);
            return;
        }
        let choice = self.block_choice(snap);
        if let Some((lead, picks)) = choice.all(self.all_asked) {
            actions.push(Action::Pick(lead.unwrap_or_default(), picks));
        }
        if self.view == View::List {
            drawing_rows(ui, theme, snap, &choice, actions);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            for block in &snap.drawing {
                let selected = choice.has(&Selected::Drawing(block.name.clone()));
                let texture = self
                    .thumbs
                    .drawing_block(ui.ctx(), env, &block.name, block.id);
                let picture = match &texture {
                    Ok(Some(t)) => Picture::Texture(t),
                    Ok(None) => Picture::Empty,
                    Err(()) => Picture::Pending,
                };
                let response = tile(ui, theme, &block.name, selected, picture);
                interactions(&response, block, snap, &choice, actions);
            }
        });
    }
}

/// The blocks of the drawing as a list: name, how many times each is
/// inserted, and whether the library has one of that name.
fn drawing_rows(
    ui: &mut egui::Ui,
    theme: &Theme,
    snap: &Snapshot,
    choice: &Choice<Selected>,
    actions: &mut Vec<Action>,
) {
    let widths = list_widths(ui);
    let names = [key!("Name"), key!("References"), key!("In library")];
    list_header(ui, theme, widths, names);
    for block in &snap.drawing {
        let selected = choice.has(&Selected::Drawing(block.name.clone()));
        let references = block.references.to_string();
        let library = if block.in_library {
            t!("Yes")
        } else {
            "".into()
        };
        let cells = [block.name.as_str(), references.as_str(), &library];
        let response = list_row(ui, theme, widths, selected, cells, None);
        interactions(&response, block, snap, choice, actions);
    }
}
