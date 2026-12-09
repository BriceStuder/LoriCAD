//! The bar above the window's panes (back, forward, up, search, filters,
//! Import, Add to library, the view) and the status line under them.

use eframe::egui;
use loricad_ui::{icons, Theme};

use super::actions::{self, Action};
use super::chrome;
use super::patterns::{PatternAction, PatternPlace, PatternSnap};
use super::snapshot::Snapshot;
use super::{Place, View, Window};
use loricad_ui::key;
use rust_i18n::t;

impl Window {
    pub(super) fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        units: &[loricad_core::InsertUnits],
        actions: &mut Vec<Action>,
    ) {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let patterns = matches!(self.place, Place::Patterns(_));
            let up = match &self.place {
                Place::Mine(p) | Place::Patterns(PatternPlace::Mine(p)) => !p.is_empty(),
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
                let hint = if patterns {
                    t!("Search patterns")
                } else {
                    t!("Search blocks")
                };
                loricad_ui::widgets::text_field(ui, theme, &mut self.search, &hint);
            });
            if !patterns {
                self.filter.menu(ui, theme, units);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if patterns {
                    let import = ui
                        .button(t!("Import"))
                        .on_hover_text(t!("Add hatch patterns from a .pat file"));
                    if import.clicked() {
                        actions.push(Action::Pattern(PatternAction::PickFile));
                    }
                } else if ui
                    .button(t!("Import"))
                    .on_hover_text(t!("Add blocks from a drawing file: .lcad, DXF or DWG"))
                    .clicked()
                {
                    actions.push(Action::ImportFile);
                }
                if !patterns
                    && ui
                        .button(t!("Add to library"))
                        .on_hover_text(t!(
                            "Add the selected objects, or a block of this drawing (LIBADD)"
                        ))
                        .clicked()
                {
                    actions.push(Action::AddObjects);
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
        actions: &mut Vec<Action>,
    ) {
        ui.horizontal(|ui| {
            if self.pattern_taken_bar(ui, actions) {
                return;
            }
            if let Some(name) = self.taken.clone() {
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
                let text = match &self.place {
                    Place::Patterns(_) => {
                        let count = patterns.subfolders.len() + patterns.items.len();
                        t!("%{count} items", count = count).into_owned()
                    }
                    _ => snap.count_text(self),
                };
                ui.weak(text);
            } else {
                ui.label(&self.status);
            }
        });
    }
}
