//! The Layer States Manager (`LAYERSTATE`): the layer states saved in the
//! drawing, with the buttons New, Restore, Update, Edit and Delete. Each
//! button is one undo step; New and Edit ask for a name and a description in
//! a form under the list.

use eframe::egui;
use loricad_ui::widgets;
use rust_i18n::t;

use super::LoriCADApp;
use crate::layer_state_ops::StateError;

const WIDTH: f32 = 640.0;
const LIST_HEIGHT: f32 = 220.0;

/// The manager while it is open.
#[derive(Default)]
pub(crate) struct Manager {
    /// The name of the selected state.
    selected: Option<String>,
    /// The form for a new state, or for editing the selected one.
    form: Option<Form>,
    /// Why the form was refused.
    problem: Option<StateError>,
}

struct Form {
    /// The state being edited, or none for a new one.
    editing: Option<String>,
    name: String,
    description: String,
}

/// What the manager shows of one state.
struct Line {
    name: String,
    description: String,
    layers: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    New,
    Restore,
    Update,
    Edit,
    Delete,
    FormOk,
    FormCancel,
    Close,
}

impl LoriCADApp {
    pub(super) fn layer_state_manager_window(&mut self, ctx: &egui::Context) {
        let Some(mut manager) = self.state.command_dialogs.layer_states.take() else {
            return;
        };
        let lines: Vec<Line> = self
            .state
            .session()
            .document()
            .layer_states()
            .iter()
            .map(|s| Line {
                name: s.name.clone(),
                description: s.description.clone(),
                layers: s.layers.len(),
            })
            .collect();
        if manager
            .selected
            .as_ref()
            .is_some_and(|n| !lines.iter().any(|l| &l.name == n))
        {
            manager.selected = None;
        }
        let theme = &self.theme;
        let (mut open, mut choice) = (true, None);

        widgets::dialog(
            ctx,
            theme,
            &t!("Layer States Manager"),
            &mut open,
            WIDTH,
            |ui| body(ui, theme, &lines, &mut manager, &mut choice),
        );

        self.layer_state_choice(choice, &mut manager, &lines);
        if choice != Some(Choice::Close) && open {
            self.state.command_dialogs.layer_states = Some(manager);
        }
    }
}

fn body(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    lines: &[Line],
    manager: &mut Manager,
    choice: &mut Option<Choice>,
) {
    if lines.is_empty() {
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(t!("No layer states are saved in this drawing."))
                .color(theme.colors.text_weak),
        );
        ui.add_space(8.0);
    } else {
        egui::ScrollArea::vertical()
            .max_height(LIST_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| table(ui, theme, lines, manager, choice));
    }
    ui.add_space(8.0);
    if let Some(form) = manager.form.as_mut() {
        egui::Grid::new("layer_state_form")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label(t!("Name:"));
                widgets::text_field(ui, theme, &mut form.name, "");
                ui.end_row();
                ui.label(t!("Description:"));
                widgets::text_field(ui, theme, &mut form.description, "");
                ui.end_row();
            });
        ui.horizontal(|ui| {
            if widgets::primary_button(ui, theme, &t!("OK")).clicked() {
                *choice = Some(Choice::FormOk);
            }
            if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                *choice = Some(Choice::FormCancel);
            }
        });
    }
    if let Some(why) = &manager.problem {
        ui.colored_label(ui.visuals().error_fg_color, why.text());
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let idle = manager.form.is_none();
        ui.add_enabled_ui(idle, |ui| {
            if widgets::secondary_button(ui, theme, &t!("New...")).clicked() {
                *choice = Some(Choice::New);
            }
        });
        ui.add_enabled_ui(idle && manager.selected.is_some(), |ui| {
            for (text, what) in [
                (t!("Restore"), Choice::Restore),
                (t!("Update"), Choice::Update),
                (t!("Edit..."), Choice::Edit),
                (t!("Delete"), Choice::Delete),
            ] {
                if widgets::secondary_button(ui, theme, &text).clicked() {
                    *choice = Some(what);
                }
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::primary_button(ui, theme, &t!("Close")).clicked() {
                *choice = Some(Choice::Close);
            }
        });
    });
}

impl LoriCADApp {
    /// Do what a button asked.
    fn layer_state_choice(
        &mut self,
        choice: Option<Choice>,
        manager: &mut Manager,
        lines: &[Line],
    ) {
        let selected = manager.selected.clone();
        match (choice, selected) {
            (Some(Choice::New), _) => {
                manager.form = Some(Form {
                    editing: None,
                    name: String::new(),
                    description: String::new(),
                });
                manager.problem = None;
            }
            (Some(Choice::Restore), Some(name)) => self.state.layer_state_restore(&name),
            (Some(Choice::Update), Some(name)) => self.state.layer_state_update(&name),
            (Some(Choice::Delete), Some(name)) => {
                self.state.layer_state_delete(&name);
                manager.selected = None;
            }
            (Some(Choice::Edit), Some(name)) => {
                let description = lines
                    .iter()
                    .find(|l| l.name == name)
                    .map(|l| l.description.clone())
                    .unwrap_or_default();
                manager.form = Some(Form {
                    editing: Some(name.clone()),
                    name,
                    description,
                });
                manager.problem = None;
            }
            (Some(Choice::FormOk), _) => {
                if let Some(form) = manager.form.take() {
                    let done = match &form.editing {
                        None => self.state.layer_state_new(&form.name, &form.description),
                        Some(old) => {
                            self.state
                                .layer_state_edit(old, &form.name, &form.description)
                        }
                    };
                    match done {
                        Ok(()) => {
                            manager.selected = Some(form.name.trim().to_owned());
                            manager.problem = None;
                        }
                        Err(why) => {
                            manager.form = Some(form);
                            manager.problem = Some(why);
                        }
                    }
                }
            }
            (Some(Choice::FormCancel), _) => {
                manager.form = None;
                manager.problem = None;
            }
            _ => {}
        }
    }
}

fn table(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    lines: &[Line],
    manager: &mut Manager,
    choice: &mut Option<Choice>,
) {
    egui::Grid::new("layer_state_table")
        .num_columns(3)
        .spacing([16.0, 6.0])
        .striped(true)
        .show(ui, |ui| {
            for heading in [t!("Name"), t!("Description"), t!("Layers")] {
                ui.label(egui::RichText::new(heading).color(theme.colors.text_weak));
            }
            ui.end_row();
            for line in lines {
                let on = manager.selected.as_deref() == Some(line.name.as_str());
                let row = ui.selectable_label(on, &line.name);
                if row.clicked() {
                    manager.selected = Some(line.name.clone());
                    manager.problem = None;
                }
                if row.double_clicked() && manager.form.is_none() {
                    *choice = Some(Choice::Restore);
                }
                ui.label(&line.description);
                ui.label(line.layers.to_string());
                ui.end_row();
            }
        });
}

#[cfg(test)]
impl LoriCADApp {
    /// For the width tests: the manager with its form for a new state up.
    pub(in crate::app) fn open_layer_state_form(&mut self) {
        self.state.command_dialogs.layer_states = Some(Manager {
            selected: None,
            form: Some(Form {
                editing: None,
                name: "Ground floor plan, doors and windows".into(),
                description: "The layers as they are plotted for the client".into(),
            }),
            problem: Some(StateError::Taken("Plan".into())),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manager_starts_with_nothing_selected_and_no_form() {
        let manager = Manager::default();
        assert!(manager.selected.is_none() && manager.form.is_none());
    }
}
