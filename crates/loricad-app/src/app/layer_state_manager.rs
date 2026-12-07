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
const FOCUS_FRAMES: u8 = 4;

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
    /// Frames left in which the name field is asked to take the keyboard
    /// (a dialog's first frames are not interactive, so once is not enough).
    focus: u8,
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
    // Esc first backs out of the form, and only then closes the dialog: the
    // dialog looks for Esc after its contents, in its own window.
    if manager.form.is_some()
        && ui
            .ctx()
            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        *choice = Some(Choice::FormCancel);
    }
    if lines.is_empty() {
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(t!("No layer states are saved in this drawing."))
                .color(theme.colors.text_weak),
        );
        ui.label(
            egui::RichText::new(t!("Choose New... to save the layers as they are now."))
                .color(theme.colors.text_weak),
        );
        ui.add_space(8.0);
    } else {
        // The list waits while a name is being typed.
        let idle = manager.form.is_none();
        egui::ScrollArea::vertical()
            .max_height(LIST_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.add_enabled_ui(idle, |ui| table(ui, theme, lines, manager, choice));
            });
    }
    ui.add_space(8.0);
    form(ui, theme, manager, choice);
    if let Some(why) = &manager.problem {
        ui.colored_label(ui.visuals().error_fg_color, why.text());
    }
    ui.add_space(6.0);
    buttons(ui, theme, manager, choice);
}

/// The name and description of a new or edited state. Enter in a field is
/// OK (once there is a name), and the form opens with the name selected.
fn form(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    manager: &mut Manager,
    choice: &mut Option<Choice>,
) {
    let Some(form) = manager.form.as_mut() else {
        return;
    };
    let heading = if form.editing.is_some() {
        t!("Edit layer state")
    } else {
        t!("New layer state")
    };
    ui.label(egui::RichText::new(heading).strong());
    ui.add_space(2.0);
    let mut enter = false;
    egui::Grid::new("layer_state_form")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(t!("Name:"));
            let name = widgets::text_field(ui, theme, &mut form.name, "");
            if form.focus > 0 {
                name.request_focus();
                form.focus -= 1;
                ui.ctx().request_repaint();
            }
            enter |= name.lost_focus();
            ui.end_row();
            ui.label(t!("Description:"));
            let description = widgets::text_field(ui, theme, &mut form.description, "");
            enter |= description.lost_focus();
            ui.end_row();
        });
    let named = !form.name.trim().is_empty();
    enter = enter && ui.input(|i| i.key_pressed(egui::Key::Enter));
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        let ok = ui.add_enabled_ui(named, |ui| widgets::primary_button(ui, theme, &t!("OK")));
        if (ok.inner.clicked() || enter) && named {
            *choice = Some(Choice::FormOk);
        }
        if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
            *choice = Some(Choice::FormCancel);
        }
    });
}

fn buttons(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    manager: &Manager,
    choice: &mut Option<Choice>,
) {
    ui.horizontal(|ui| {
        let idle = manager.form.is_none();
        ui.add_enabled_ui(idle, |ui| {
            let new = widgets::secondary_button(ui, theme, &t!("New..."))
                .on_hover_text(t!("Save the layers as they are now under a new name"));
            if new.clicked() {
                *choice = Some(Choice::New);
            }
        });
        ui.add_enabled_ui(idle && manager.selected.is_some(), |ui| {
            for (text, tip, what) in [
                (
                    t!("Restore"),
                    t!("Put the layers back as this state has them"),
                    Choice::Restore,
                ),
                (
                    t!("Update"),
                    t!("Save the layers as they are now over this state"),
                    Choice::Update,
                ),
                (
                    t!("Edit..."),
                    t!("Change this state's name and description"),
                    Choice::Edit,
                ),
                (
                    t!("Delete"),
                    t!("Delete this state (Undo brings it back)"),
                    Choice::Delete,
                ),
            ] {
                if widgets::secondary_button(ui, theme, &text)
                    .on_hover_text(tip)
                    .clicked()
                {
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
                    focus: FOCUS_FRAMES,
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
                    focus: FOCUS_FRAMES,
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
                ui.set_min_width(150.0);
                let row = ui.selectable_label(on, &line.name);
                if row.clicked() {
                    manager.selected = Some(line.name.clone());
                    manager.problem = None;
                }
                if row.double_clicked() && manager.form.is_none() {
                    *choice = Some(Choice::Restore);
                }
                ui.set_min_width(300.0);
                ui.add(egui::Label::new(&line.description).truncate())
                    .on_hover_text(&line.description);
                ui.label(
                    egui::RichText::new(line.layers.to_string()).color(theme.colors.text_weak),
                );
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
                focus: 0,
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
