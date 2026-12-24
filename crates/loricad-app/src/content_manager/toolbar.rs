//! The bar above the window's panes (back, forward, up, search, filters,
//! Import, Add to library, the view) and the status line under them.

use eframe::egui;
use loricad_ui::{icons, Theme};

use super::actions::{self, Action};
use super::chrome;
use super::kinds::Shelves;
use super::patterns::{PatternAction, PatternPlace, PatternSnap};
use super::shelf::ShelfPlace;
use super::snapshot::Snapshot;
use super::{Place, View, Window};
use loricad_ui::i18n::tr;
use loricad_ui::key;
use rust_i18n::t;

impl Window {
    pub(super) fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        snap: &Snapshot,
        shelves: Option<&Shelves>,
        actions: &mut Vec<Action>,
    ) {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            // For a kind other than blocks: the search's hint, the Import
            // button's tip and what it asks for, and whether it has pictures.
            let kind = match (&self.place, shelves) {
                (Place::Patterns(_), _) => Some(super::kinds::Bar {
                    search: key!("Search patterns"),
                    import: Some((
                        key!("Add hatch patterns from a .pat file"),
                        Action::Pattern(PatternAction::PickFile),
                    )),
                    manager: None,
                    pictures: true,
                }),
                (_, Some(shown)) => Some(shown.bar()),
                _ => None,
            };
            let up = match (&self.place, self.place.shelf()) {
                (Place::Mine(p) | Place::Patterns(PatternPlace::Mine(p)), _)
                | (_, Some(ShelfPlace::Mine(p))) => !p.is_empty(),
                _ => false,
            };
            let nav = [
                (
                    icons::CONTENT_BACK,
                    !self.back.is_empty(),
                    key!("Back"),
                    Action::Back,
                ),
                (
                    icons::CONTENT_FORWARD,
                    !self.forward.is_empty(),
                    key!("Forward"),
                    Action::Forward,
                ),
                (icons::CONTENT_UP, up, key!("Up one level"), Action::Up),
            ];
            for (icon, enabled, tip, action) in nav {
                if chrome::icon_button(ui, theme, icon, false, enabled, tip).clicked() {
                    actions.push(action);
                }
            }
            ui.add_space(6.0);
            ui.allocate_ui(egui::vec2(240.0, 24.0), |ui| {
                let hint = match &kind {
                    Some(bar) => tr(bar.search),
                    None => t!("Search blocks"),
                };
                loricad_ui::widgets::text_field(ui, theme, &mut self.search, &hint);
            });
            if kind.is_none() {
                self.filter.menu(ui, theme, &snap.units);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(bar) = &kind {
                    if let Some((tip, pick)) = &bar.import {
                        if ui.button(t!("Import")).on_hover_text(tr(tip)).clicked() {
                            actions.push(pick.clone());
                        }
                    }
                    if let Some((icon, tip, open)) = &bar.manager {
                        if chrome::icon_button(ui, theme, *icon, false, true, tip).clicked() {
                            actions.push(open.clone());
                        }
                    }
                } else {
                    import_menu(ui, actions);
                }
                if kind.is_none()
                    && ui
                        .button(t!("Add to library"))
                        .on_hover_text(t!(
                            "Add the selected objects, or a block of this drawing (LIBADD)"
                        ))
                        .clicked()
                {
                    // The drawing's blocks chosen here, else LIBADD.
                    actions.push(match self.drawing_blocks_chosen(snap) {
                        names if names.is_empty() => Action::AddObjects,
                        names => Action::AddAllFromDrawing(names),
                    });
                }
                if kind.as_ref().is_some_and(|bar| !bar.pictures) {
                    return;
                }
                ui.add_space(6.0);
                chrome::segmented(
                    ui,
                    theme,
                    &mut self.view,
                    &[
                        (View::List, icons::HOME_VIEW_LIST, key!("List")),
                        (View::Grid, icons::HOME_VIEW_GRID, key!("Thumbnails")),
                    ],
                );
            });
        });
        ui.add_space(2.0);
    }

    pub(super) fn status_bar(
        &mut self,
        ui: &mut egui::Ui,
        snap: &Snapshot,
        patterns: &PatternSnap,
        shelves: Option<&Shelves>,
        actions: &mut Vec<Action>,
    ) {
        ui.horizontal(|ui| {
            if self.pattern_taken_bar(ui, actions)
                || shelves.is_some_and(|shown| self.shelf_question(ui, shown, actions))
            {
                return;
            }
            if let Some(name) = self.taken.first().cloned() {
                ui.label(t!("The library already has \"%{name}\":", name = name));
                if ui.button(t!("Keep both")).clicked() {
                    actions.push(Action::AddFromDrawing(
                        name.clone(),
                        actions::Taken::KeepBoth,
                    ));
                }
                if ui.button(t!("Replace it")).clicked() {
                    actions.push(Action::AddFromDrawing(
                        name.clone(),
                        actions::Taken::Replace,
                    ));
                }
                if ui.button(t!("Cancel")).clicked() {
                    actions.push(Action::DropOffer);
                }
            } else if self.status.is_empty() {
                let text = match (&self.place, shelves) {
                    (Place::Patterns(_), _) => {
                        let count = patterns.subfolders.len() + patterns.items.len();
                        t!("%{count} items", count = count).into_owned()
                    }
                    (_, Some(shown)) => t!("%{count} items", count = shown.count()).into_owned(),
                    _ => snap.count_text(self),
                };
                ui.weak(text);
            } else {
                ui.label(&self.status);
            }
        });
    }
}

/// The blocks' Import button: a file's blocks, or a folder's files.
fn import_menu(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    let menu = ui.menu_button(t!("Import"), |ui| {
        let file = ui
            .button(t!("A file..."))
            .on_hover_text(t!("Add blocks from a drawing file: .lcad, DXF or DWG"));
        if file.clicked() {
            actions.push(Action::ImportFile);
            ui.close();
        }
        let folder = ui
            .button(t!("A folder..."))
            .on_hover_text(t!("Add each drawing file of a folder as a block"));
        if folder.clicked() {
            actions.push(Action::ImportFolder);
            ui.close();
        }
    });
    menu.response
        .on_hover_text(t!("Add blocks from a file or a folder"));
}
