//! The contents and details panes while a patterns' place is shown.

use eframe::egui;
use loricad_content::blocks_payload::folder;
use loricad_ui::{icons, key, Theme};
use rust_i18n::t;

use super::super::actions::Action;
use super::super::contents::{tile, Picture};
use super::super::list::{empty_state, list_header, list_row, list_widths};
use super::super::name_edit::{name_line, NameEdit};
use super::super::{View, Window};
use super::tree::DraggedPattern;
use super::{Chosen, Item, PatternAction, PatternEditing, PatternPlace, PatternSnap};
use crate::hatch_thumbs::paint_def;

fn act(a: PatternAction) -> Action {
    Action::Pattern(a)
}

impl Window {
    pub(in crate::content_manager) fn pattern_contents(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        place: &PatternPlace,
        snap: &PatternSnap,
        actions: &mut Vec<Action>,
    ) {
        if self.patterns.import.is_some() {
            let mut asked = Vec::new();
            self.pattern_import_panel(ui, &mut asked);
            actions.extend(asked.into_iter().map(act));
            return;
        }
        if let (Some(problem), false) = (&snap.problem, *place == PatternPlace::BuiltIn) {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(problem);
                ui.weak(t!(
                    "Choose the folder on Settings > Files > Block library folder."
                ));
            });
            return;
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(title(place))
                    .size(theme.font_size_heading)
                    .color(theme.colors.text),
            );
            if *place == PatternPlace::Trash && !snap.items.is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t!("Empty the Trash")).clicked() {
                        actions.push(act(PatternAction::EmptyTrash));
                    }
                });
            }
        });
        self.pattern_edit_bar(ui, actions);
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| self.pattern_items(ui, theme, place, snap, actions));
    }

    fn pattern_items(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        place: &PatternPlace,
        snap: &PatternSnap,
        actions: &mut Vec<Action>,
    ) {
        if snap.subfolders.is_empty() && snap.items.is_empty() {
            let text = match place {
                PatternPlace::Favourites => {
                    key!("No favourites yet: pick a pattern and choose Favourite.")
                }
                PatternPlace::Trash => key!("The Trash is empty."),
                _ => key!("Nothing here yet. Add patterns from a .pat file with Import."),
            };
            let narrowed = !self.search.trim().is_empty();
            empty_state(ui, theme, narrowed, text);
            return;
        }
        let chosen = self.patterns.chosen.clone();
        match self.view {
            View::Grid => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    for path in &snap.subfolders {
                        let go = tile(ui, theme, folder::name(path), false, Picture::Folder);
                        if go.double_clicked() {
                            actions.push(Action::Go(super::super::Place::Patterns(
                                PatternPlace::Mine(path.clone()),
                            )));
                        }
                    }
                    for item in &snap.items {
                        let label = if item.favourite {
                            format!("\u{2605} {}", item.def.name)
                        } else {
                            item.def.name.clone()
                        };
                        let on = chosen.as_ref() == Some(&item.chosen);
                        let response = tile(ui, theme, &label, on, Picture::Hatch(&item.def));
                        interactions(&response, item, actions);
                    }
                });
            }
            View::List => {
                let widths = list_widths(ui);
                list_header(
                    ui,
                    theme,
                    widths,
                    [key!("Name"), key!("Unit"), key!("Description")],
                );
                for path in &snap.subfolders {
                    let kind = t!("Folder");
                    let row = list_row(
                        ui,
                        theme,
                        widths,
                        false,
                        [folder::name(path), &kind, ""],
                        Some(icons::CONTENT_FOLDER),
                    );
                    if row.double_clicked() {
                        actions.push(Action::Go(super::super::Place::Patterns(
                            PatternPlace::Mine(path.clone()),
                        )));
                    }
                }
                for item in &snap.items {
                    let on = chosen.as_ref() == Some(&item.chosen);
                    let unit = unit_name(item.def.metric);
                    let icon = item.favourite.then_some(icons::CONTENT_FAVOURITE);
                    let cells = [item.def.name.as_str(), &unit, &item.def.description];
                    let response = list_row(ui, theme, widths, on, cells, icon);
                    interactions(&response, item, actions);
                }
            }
        }
    }

    /// The row for typing a folder's name.
    fn pattern_edit_bar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let (label, text) = match &mut self.patterns.editing {
            Some(PatternEditing::NewFolder { text, .. }) => (t!("New folder name"), text),
            Some(PatternEditing::RenameFolder { text, .. }) => (t!("Folder name"), text),
            _ => return,
        };
        let (mut accept, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            ui.label(label);
            let id = egui::Id::unique("content_manager_pattern_folder_name");
            let typing_here = ui.memory(|m| m.has_focus(id));
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add(egui::TextEdit::singleline(text).id(id).desired_width(200.0))
                .request_focus();
            accept = ui.button(t!("OK")).clicked() || (typing_here && enter);
            cancel =
                ui.button(t!("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        });
        let name = text.trim().to_owned();
        if cancel {
            actions.push(act(PatternAction::Edit(None)));
        } else if accept {
            match &self.patterns.editing {
                Some(PatternEditing::NewFolder { parent, .. }) => {
                    actions.push(act(PatternAction::NewFolder(folder::join(parent, &name))))
                }
                Some(PatternEditing::RenameFolder { path, .. }) => {
                    let to = folder::join(folder::parent(path), &name);
                    actions.push(act(PatternAction::RenameFolder(path.clone(), to)));
                }
                _ => {}
            }
        }
    }

    pub(in crate::content_manager) fn pattern_details(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        snap: &PatternSnap,
        actions: &mut Vec<Action>,
    ) {
        ui.add_space(4.0);
        let Some(item) = &snap.chosen else {
            ui.weak(t!(
                "Choose a pattern to see its details. Double-click a pattern to hatch with it."
            ));
            return;
        };
        ui.horizontal_top(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(120.0, 120.0), egui::Sense::hover());
            let c = &theme.colors;
            ui.painter().rect_filled(rect, 3.0, c.canvas_bg);
            paint_def(ui.painter(), rect.shrink(4.0), &item.def, c.text);
            ui.add_space(8.0);
            ui.vertical(|ui| self.pattern_facts(ui, theme, item, actions));
        });
    }

    fn pattern_facts(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        item: &Item,
        actions: &mut Vec<Action>,
    ) {
        let name = item.def.name.clone();
        let lines = item.def.lines.len();
        let facts = |ui: &mut egui::Ui| {
            ui.weak(t!("%{count} lines", count = lines));
        };
        match &item.chosen {
            Chosen::Library(id) => {
                let id = *id;
                let typing = match &mut self.patterns.editing {
                    Some(PatternEditing::Rename { id: on, text }) if *on == id => Some(text),
                    _ => None,
                };
                match name_line(ui, theme, &name, facts, typing) {
                    NameEdit::Start => {
                        actions.push(act(PatternAction::Edit(Some(PatternEditing::Rename {
                            id,
                            text: name.clone(),
                        }))))
                    }
                    NameEdit::Accept(text) => actions.push(act(PatternAction::Rename(id, text))),
                    NameEdit::Cancel => actions.push(act(PatternAction::Edit(None))),
                    NameEdit::Nothing => {}
                }
                self.description_field(ui, id, &item.def.description, actions);
                ui.horizontal(|ui| {
                    ui.label(t!("Sizes in"));
                    let mut metric = item.def.metric;
                    ui.radio_value(&mut metric, true, t!("millimetres"));
                    ui.radio_value(&mut metric, false, t!("inches"));
                    if metric != item.def.metric {
                        actions.push(act(PatternAction::SetMetric(id, metric)));
                    }
                });
                ui.horizontal(|ui| {
                    hatch_and_favourite(ui, item, actions);
                    if ui.button(t!("Delete")).clicked() {
                        actions.push(act(PatternAction::Delete(id)));
                    }
                });
            }
            Chosen::BuiltIn(_) => {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&name)
                            .size(theme.font_size_heading)
                            .color(theme.colors.text),
                    );
                    facts(ui);
                });
                ui.label(&item.def.description);
                ui.weak(t!(
                    "Built in, sizes in %{unit}.",
                    unit = unit_name(item.def.metric)
                ));
                ui.horizontal(|ui| hatch_and_favourite(ui, item, actions));
            }
            Chosen::Trashed(id) => {
                ui.strong(&name);
                ui.label(&item.def.description);
                if ui.button(t!("Restore")).clicked() {
                    actions.push(act(PatternAction::Restore(*id)));
                }
            }
        }
    }

    /// The description, saved when Enter is pressed or the field is left.
    fn description_field(
        &mut self,
        ui: &mut egui::Ui,
        id: i64,
        saved: &str,
        actions: &mut Vec<Action>,
    ) {
        let text = match &mut self.patterns.description {
            Some((on, text)) if *on == id => text,
            buffer => &mut buffer.insert((id, saved.to_owned())).1,
        };
        let response = ui.add(
            egui::TextEdit::singleline(text)
                .hint_text(t!("Description"))
                .desired_width(320.0),
        );
        if response.lost_focus() && text.trim() != saved {
            actions.push(act(PatternAction::Describe(id, text.clone())));
        } else if !response.has_focus() && text.as_str() != saved {
            // The pattern changed elsewhere (renamed, restored...).
            *text = saved.to_owned();
        }
    }
}

/// Click to choose, double-click to hatch, drag a library pattern to a
/// folder, right-click for the menu.
fn interactions(response: &egui::Response, item: &Item, actions: &mut Vec<Action>) {
    if response.clicked() {
        actions.push(act(PatternAction::Choose(Some(item.chosen.clone()))));
    }
    let trashed = matches!(item.chosen, Chosen::Trashed(_));
    if response.double_clicked() && !trashed {
        actions.push(act(PatternAction::Hatch(item.def.name.clone())));
    }
    if let Chosen::Library(id) = item.chosen {
        if response.drag_started() {
            response.dnd_set_drag_payload(DraggedPattern(id));
        }
    }
    response.context_menu(|ui| {
        match item.chosen {
            Chosen::Trashed(id) => {
                if ui.button(t!("Restore")).clicked() {
                    actions.push(act(PatternAction::Restore(id)));
                    ui.close();
                }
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
                item.def.name.clone(),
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
                actions.push(act(PatternAction::Delete(id)));
                ui.close();
            }
        }
    });
}

fn hatch_and_favourite(ui: &mut egui::Ui, item: &Item, actions: &mut Vec<Action>) {
    if ui.button(t!("Hatch with it")).clicked() {
        actions.push(act(PatternAction::Hatch(item.def.name.clone())));
    }
    let favourite = if item.favourite {
        t!("Remove from Favourites")
    } else {
        t!("Add to Favourites")
    };
    if ui.button(favourite).clicked() {
        actions.push(act(PatternAction::Favourite(
            item.def.name.clone(),
            !item.favourite,
        )));
    }
}

fn unit_name(metric: bool) -> String {
    if metric {
        t!("millimetres").into_owned()
    } else {
        t!("inches").into_owned()
    }
}

fn title(place: &PatternPlace) -> String {
    match place {
        PatternPlace::Mine(path) if path.is_empty() => t!("My patterns").into_owned(),
        PatternPlace::Mine(path) => format!("{} / {}", t!("My patterns"), path.replace('/', " / ")),
        PatternPlace::BuiltIn => t!("Built-in patterns").into_owned(),
        PatternPlace::Favourites => t!("Favourite patterns").into_owned(),
        PatternPlace::Trash => t!("Patterns in the Trash").into_owned(),
    }
}
