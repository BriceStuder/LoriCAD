//! What the mouse does on a library block of the contents pane, its
//! right-click menu, and what is done to several blocks at once.

use eframe::egui;
use loricad_content::blocks_payload::BlockUuid;
use loricad_content::library::BlockInfo;
use rust_i18n::t;

use super::actions::Action;
use super::picks::{batch_buttons, library_ids, opened, Batch, Choice, Pickable};
use super::snapshot::Snapshot;
use super::unit_menu::change_unit_menu;
use super::{Editing, Place, Selected, Window};
use crate::block_export::Exported;

impl Window {
    /// What is chosen among the blocks shown.
    pub(super) fn block_choice(&self, snap: &Snapshot) -> Choice<Selected> {
        let order = match &self.place {
            Place::Drawing => {
                let blocks = snap.drawing.iter();
                blocks.map(|b| Selected::Drawing(b.name.clone())).collect()
            }
            Place::Trash => {
                let items = snap.trash.iter();
                items.map(|t| Selected::Trashed(t.id)).collect()
            }
            _ => {
                let blocks = snap.shown.iter();
                blocks.map(|b| Selected::Block(b.id)).collect()
            }
        };
        let block = !matches!(self.selected, Selected::Nothing | Selected::Folder(_));
        let lead = block.then(|| self.selected.clone());
        Choice::new(lead, &self.picks, order)
    }

    /// The names of the drawing's blocks chosen in This drawing.
    pub(super) fn drawing_blocks_chosen(&self, snap: &Snapshot) -> Vec<String> {
        let choice = self.block_choice(snap);
        let names = choice.chosen().iter().filter_map(Pickable::drawing_name);
        names.map(str::to_owned).collect()
    }
}

impl Pickable for Selected {
    type Id = BlockUuid;
    type TrashId = u64;
    fn library_id(&self) -> Option<BlockUuid> {
        match self {
            Selected::Block(id) => Some(*id),
            _ => None,
        }
    }
    fn trash_id(&self) -> Option<u64> {
        match self {
            Selected::Trashed(id) => Some(*id),
            _ => None,
        }
    }
    fn drawing_name(&self) -> Option<&str> {
        match self {
            Selected::Drawing(name) => Some(name),
            _ => None,
        }
    }
}

/// Whether `item` is a favourite block.
pub(super) fn is_favourite(snap: &Snapshot, item: &Selected) -> bool {
    let id = item.library_id();
    snap.shown.iter().any(|b| Some(b.id) == id && b.favourite)
}

/// The action for what was asked of several blocks.
pub(super) fn batch_action(what: Batch<Selected>) -> Action {
    match what {
        Batch::Favourite(items, on) => Action::Favourite(library_ids(&items), on),
        Batch::Delete(ids) => Action::Delete(ids),
        Batch::Restore(ids) => Action::Restore(ids),
        Batch::Add(names) => Action::AddAllFromDrawing(names),
    }
}

/// Click to choose (with Ctrl or Shift, several), double-click to insert,
/// drag to a folder, right-click for the menu.
pub(super) fn block_interactions(
    response: &egui::Response,
    block: &BlockInfo,
    snap: &Snapshot,
    choice: &Choice<Selected>,
    actions: &mut Vec<Action>,
) {
    let item = Selected::Block(block.id);
    if let Some((lead, picks)) = choice.touched(response, &item) {
        actions.push(Action::Pick(lead.unwrap_or_default(), picks));
    }
    if opened(response) {
        actions.push(Action::Insert(block.id));
    }
    if response.drag_started() {
        response.dnd_set_drag_payload(library_ids(&choice.with(&item)));
    }
    response.context_menu(|ui| {
        let chosen = choice.with(&item);
        if chosen.len() < 2 {
            library_menu(ui, block.id, &block.name, block.favourite, actions);
        } else if let Some(what) = batch_buttons(ui, &chosen, |c| is_favourite(snap, c)) {
            actions.push(batch_action(what));
            ui.close();
        }
        change_unit_menu(ui, snap, &chosen, actions);
    });
}

/// Insert, favourite, rename, export or delete a library block.
fn library_menu(
    ui: &mut egui::Ui,
    id: BlockUuid,
    name: &str,
    favourite: bool,
    actions: &mut Vec<Action>,
) {
    if ui.button(t!("Insert")).clicked() {
        actions.push(Action::Insert(id));
        ui.close();
    }
    let star = if favourite {
        t!("Remove from Favourites")
    } else {
        t!("Add to Favourites")
    };
    if ui.button(star).clicked() {
        actions.push(Action::Favourite(vec![id], !favourite));
        ui.close();
    }
    if ui.button(t!("Rename")).clicked() {
        actions.push(Action::Select(Selected::Block(id)));
        actions.push(Action::Edit(Some(Editing::RenameBlock {
            id,
            text: name.to_owned(),
        })));
        ui.close();
    }
    if ui.button(t!("Export...")).clicked() {
        actions.push(Action::Export(Exported::Library(id)));
        ui.close();
    }
    if ui.button(t!("Delete")).clicked() {
        actions.push(Action::Delete(vec![id]));
        ui.close();
    }
}
