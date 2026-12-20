//! What the mouse does on a pattern of the contents pane, its right-click
//! menu, and what is done to several patterns at once.

use eframe::egui;
use rust_i18n::t;

use super::super::actions::Action;
use super::super::picks::{batch_buttons, library_ids, opened, Batch, Choice, Picks};
use super::pane::hatch_with;
use super::tree::DraggedPatterns;
use super::{Chosen, Item, PatternAction, PatternEditing, PatternSnap, PatternState};

fn act(a: PatternAction) -> Action {
    Action::Pattern(a)
}

impl PatternState {
    /// What is chosen among the patterns shown.
    pub(super) fn choice(&self, snap: &PatternSnap) -> Choice<Chosen> {
        let order = snap.items.iter().map(|i| i.chosen.clone()).collect();
        Choice::new(self.chosen.clone(), &self.picks, order)
    }

    /// Forgets what was chosen, on going to another place.
    pub(in crate::content_manager) fn pick_nothing(&mut self) {
        self.chosen = None;
        self.picks = Picks::default();
    }

    /// Makes `chosen` the pattern the details show, with `picks` the others
    /// chosen. A name or description being typed was for the last one.
    pub(super) fn pick(&mut self, chosen: Option<Chosen>, picks: Picks<Chosen>) {
        let renaming = matches!(self.editing, Some(PatternEditing::Rename { .. }));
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

/// Whether `item` is a favourite pattern.
pub(super) fn is_favourite(snap: &PatternSnap, item: &Chosen) -> bool {
    let mut items = snap.items.iter();
    items.any(|i| i.chosen == *item && i.favourite)
}

/// The action for what was asked of several patterns.
pub(super) fn batch_action(what: Batch<Chosen>, snap: &PatternSnap) -> Action {
    act(match what {
        Batch::Favourite(chosen, on) => {
            let items = snap.items.iter().filter(|i| chosen.contains(&i.chosen));
            PatternAction::Favourite(items.map(|i| i.def.name.clone()).collect(), on)
        }
        Batch::Delete(ids) => PatternAction::Delete(ids),
        Batch::Restore(ids) => PatternAction::Restore(ids),
        Batch::Add(names) => PatternAction::AddAllFromDrawing(names),
    })
}

/// Click to choose (with Ctrl or Shift, several), double-click to hatch,
/// drag library patterns to a folder, right-click for the menu.
pub(super) fn interactions(
    response: &egui::Response,
    item: &Item,
    snap: &PatternSnap,
    choice: &Choice<Chosen>,
    actions: &mut Vec<Action>,
) {
    if let Some((lead, picks)) = choice.touched(response, &item.chosen) {
        actions.push(act(PatternAction::Pick(lead, picks)));
    }
    let trashed = matches!(item.chosen, Chosen::Trashed(_));
    if opened(response) && !trashed {
        actions.push(act(hatch_with(item)));
    }
    if matches!(item.chosen, Chosen::Library(_)) && response.drag_started() {
        let ids = library_ids(&choice.with(&item.chosen));
        response.dnd_set_drag_payload(DraggedPatterns(ids));
    }
    response.context_menu(|ui| {
        let chosen = choice.with(&item.chosen);
        if chosen.len() < 2 {
            item_menu(ui, item, actions);
        } else if let Some(what) = batch_buttons(ui, &chosen, |c| is_favourite(snap, c)) {
            actions.push(batch_action(what, snap));
            ui.close();
        }
    });
}

/// The menu of one pattern.
fn item_menu(ui: &mut egui::Ui, item: &Item, actions: &mut Vec<Action>) {
    match item.chosen {
        Chosen::Trashed(id) => {
            if ui.button(t!("Restore")).clicked() {
                actions.push(act(PatternAction::Restore(vec![id])));
                ui.close();
            }
            return;
        }
        Chosen::Drawing(_) => {
            super::drawing::menu(ui, item, actions);
            return;
        }
        Chosen::Library(_) | Chosen::BuiltIn(_) => {}
    }
    if ui.button(t!("Hatch with it")).clicked() {
        actions.push(act(PatternAction::Hatch(item.def.name.clone())));
        ui.close();
    }
    let favourite = if item.favourite {
        t!("Remove from Favourites")
    } else {
        t!("Add to Favourites")
    };
    if ui.button(favourite).clicked() {
        actions.push(act(PatternAction::Favourite(
            vec![item.def.name.clone()],
            !item.favourite,
        )));
        ui.close();
    }
    if let Chosen::Library(id) = item.chosen {
        if ui.button(t!("Rename")).clicked() {
            actions.push(act(PatternAction::Choose(Some(item.chosen.clone()))));
            actions.push(act(PatternAction::Edit(Some(PatternEditing::Rename {
                id,
                text: item.def.name.clone(),
            }))));
            ui.close();
        }
        if ui.button(t!("Delete")).clicked() {
            actions.push(act(PatternAction::Delete(vec![id])));
            ui.close();
        }
    }
}
