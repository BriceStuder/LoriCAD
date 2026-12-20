//! What the mouse does on a definition of the contents pane, its right-click
//! menu, and what is done to several definitions at once.

use eframe::egui;
use loricad_content::library::Stored;
use rust_i18n::t;

use super::super::actions::Action;
use super::super::picks::{batch_buttons, library_ids, opened, Batch, Choice, Pickable, Picks};
use super::drawing::add_button;
use super::pane::use_and_favourite;
use super::tree::Dragged;
use super::{Chosen, Item, ShelfAction, ShelfEditing, ShelfKind, ShelfSnap, ShelfState};

impl Pickable for Chosen {
    type Id = i64;
    type TrashId = i64;
    fn library_id(&self) -> Option<i64> {
        match self {
            Chosen::Library(id) => Some(*id),
            _ => None,
        }
    }
    fn trash_id(&self) -> Option<i64> {
        match self {
            Chosen::Trashed(id) => Some(*id),
            _ => None,
        }
    }
    fn drawing_name(&self) -> Option<&str> {
        match self {
            Chosen::Drawing(name) => Some(name),
            _ => None,
        }
    }
}

impl<D> ShelfState<D> {
    /// What is chosen among the definitions shown.
    pub(super) fn choice(&self, snap: &ShelfSnap<D>) -> Choice<Chosen> {
        let order = snap.items.iter().map(|i| i.chosen.clone()).collect();
        Choice::new(self.chosen.clone(), &self.picks, order)
    }

    /// Makes `chosen` the definition the details show, with `picks` the
    /// others chosen. A name or description being typed was for the last one.
    pub(super) fn pick(&mut self, chosen: Option<Chosen>, picks: Picks<Chosen>) {
        let renaming = matches!(self.editing, Some(ShelfEditing::Rename { .. }));
        if renaming && (self.chosen != chosen || picks.many()) {
            self.editing = None;
        }
        if self.chosen != chosen {
            self.description = None;
        }
        self.chosen = chosen;
        self.picks = picks;
    }
}

/// Whether `item` is a favourite definition.
pub(super) fn is_favourite<D>(snap: &ShelfSnap<D>, item: &Chosen) -> bool {
    let mut items = snap.items.iter();
    items.any(|i| i.chosen == *item && i.favourite)
}

/// The action for what was asked of several definitions.
pub(super) fn batch_action<K: ShelfKind>(what: Batch<Chosen>, snap: &ShelfSnap<K::Def>) -> Action {
    K::act(match what {
        Batch::Favourite(chosen, on) => {
            let items = snap.items.iter().filter(|i| chosen.contains(&i.chosen));
            ShelfAction::Favourite(items.map(|i| i.def.name().to_owned()).collect(), on)
        }
        Batch::Delete(ids) => ShelfAction::Delete(ids),
        Batch::Restore(ids) => ShelfAction::Restore(ids),
        Batch::Add(names) => ShelfAction::AddAllFromDrawing(names),
    })
}

/// Click to choose (with Ctrl or Shift, several), double-click to use, drag
/// library definitions to a folder, right-click for the menu.
pub(super) fn interactions<K: ShelfKind>(
    response: &egui::Response,
    item: &Item<K::Def>,
    snap: &ShelfSnap<K::Def>,
    choice: &Choice<Chosen>,
    actions: &mut Vec<Action>,
) {
    if let Some((lead, picks)) = choice.touched(response, &item.chosen) {
        actions.push(K::act(ShelfAction::Pick(lead, picks)));
    }
    if opened(response) {
        let name = item.def.name().to_owned();
        match item.chosen {
            Chosen::Trashed(_) => {}
            Chosen::Drawing(_) => actions.push(K::act(ShelfAction::InDrawing(name))),
            _ => actions.push(K::act(ShelfAction::Use(name, false))),
        }
    }
    if matches!(item.chosen, Chosen::Library(_)) && response.drag_started() {
        let ids = library_ids(&choice.with(&item.chosen));
        response.dnd_set_drag_payload(Dragged::<K>::new(ids));
    }
    response.context_menu(|ui| {
        let chosen = choice.with(&item.chosen);
        if chosen.len() < 2 {
            item_menu::<K>(ui, item, actions);
        } else if let Some(what) = batch_buttons(ui, &chosen, |c| is_favourite(snap, c)) {
            actions.push(batch_action::<K>(what, snap));
            ui.close();
        }
    });
}

/// The menu of one definition.
fn item_menu<K: ShelfKind>(ui: &mut egui::Ui, item: &Item<K::Def>, actions: &mut Vec<Action>) {
    if let Chosen::Trashed(id) = item.chosen {
        if ui.button(t!("Restore")).clicked() {
            actions.push(K::act(ShelfAction::Restore(vec![id])));
            ui.close();
        }
        return;
    }
    if let Chosen::Drawing(_) = item.chosen {
        if add_button::<K>(ui, item, actions) {
            ui.close();
        }
        return;
    }
    if use_and_favourite::<K>(ui, item, actions) {
        ui.close();
    }
    if let Chosen::Library(id) = item.chosen {
        if ui.button(t!("Rename")).clicked() {
            actions.push(K::act(ShelfAction::Choose(Some(item.chosen.clone()))));
            let text = item.def.name().to_owned();
            let editing = ShelfEditing::Rename { id, text };
            actions.push(K::act(ShelfAction::Edit(Some(editing))));
            ui.close();
        }
        if ui.button(t!("Delete")).clicked() {
            actions.push(K::act(ShelfAction::Delete(vec![id])));
            ui.close();
        }
    }
}
