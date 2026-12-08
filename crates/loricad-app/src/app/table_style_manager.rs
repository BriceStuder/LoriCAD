//! The Table Style Manager (`TABLESTYLE`): the table styles saved in the
//! drawing, with the buttons New, Modify, Set Current and Delete. New and
//! Modify open a form under the list; each button is one undo step.

use eframe::egui;
use loricad_core::{RowKind, TableStyle, TextStyleId};
use loricad_ui::widgets;
use rust_i18n::t;

use super::LoriCADApp;
use crate::table_style_ops::StyleError;

const WIDTH: f32 = 620.0;
const LIST_HEIGHT: f32 = 200.0;
const FOCUS_FRAMES: u8 = 4;

/// The manager while it is open.
#[derive(Default)]
pub(crate) struct Manager {
    /// The name of the selected style.
    selected: Option<String>,
    form: Option<Form>,
    /// Why the form was refused.
    problem: Option<StyleError>,
}

struct Form {
    /// The style being changed, or none for a new one.
    editing: Option<String>,
    /// Frames left in which the name field is asked to take the keyboard.
    focus: u8,
    style: TableStyle,
    /// The kind of row whose cell style is shown.
    cell: RowKind,
}

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    New,
    Modify,
    SetCurrent,
    Delete,
    FormOk,
    FormCancel,
    Close,
}

/// What the manager shows of the drawing.
struct View {
    styles: Vec<TableStyle>,
    current: String,
    text_styles: Vec<(TextStyleId, String)>,
}

impl LoriCADApp {
    pub(super) fn table_style_manager_window(&mut self, ctx: &egui::Context) {
        let Some(mut manager) = self.state.command_dialogs.table_styles.take() else {
            return;
        };
        let doc = self.state.session().document();
        let view = View {
            styles: doc.table_styles().to_vec(),
            current: doc.current_table_style().name.clone(),
            text_styles: doc
                .text_styles()
                .iter()
                .map(|s| (s.id, s.name.clone()))
                .collect(),
        };
        if manager
            .selected
            .as_ref()
            .is_some_and(|n| !view.styles.iter().any(|s| &s.name == n))
        {
            manager.selected = None;
        }
        let theme = &self.theme;
        let (mut open, mut choice) = (true, None);
        widgets::dialog(
            ctx,
            theme,
            &t!("Table Style Manager"),
            &mut open,
            WIDTH,
            |ui| body(ui, theme, &view, &mut manager, &mut choice),
        );
        self.table_style_choice(choice, &mut manager, &view);
        if choice != Some(Choice::Close) && open {
            self.state.command_dialogs.table_styles = Some(manager);
        }
    }

    /// Do what a button asked.
    fn table_style_choice(&mut self, choice: Option<Choice>, manager: &mut Manager, view: &View) {
        let selected = manager.selected.clone();
        let find = |name: &str| view.styles.iter().find(|s| s.name == name).cloned();
        match (choice, selected) {
            (Some(Choice::New), _) => {
                let mut style = find(&view.current).unwrap_or_else(TableStyle::standard);
                style.name = String::new();
                manager.form = Some(Form {
                    editing: None,
                    focus: FOCUS_FRAMES,
                    style,
                    cell: RowKind::Data,
                });
                manager.problem = None;
            }
            (Some(Choice::Modify), Some(name)) => {
                if let Some(style) = find(&name) {
                    manager.form = Some(Form {
                        editing: Some(name),
                        focus: FOCUS_FRAMES,
                        style,
                        cell: RowKind::Data,
                    });
                    manager.problem = None;
                }
            }
            (Some(Choice::SetCurrent), Some(name)) => self.state.table_style_set_current(&name),
            (Some(Choice::Delete), Some(name)) => match self.state.table_style_delete(&name) {
                Ok(()) => manager.selected = None,
                Err(why) => manager.problem = Some(why),
            },
            (Some(Choice::FormOk), _) => {
                if let Some(form) = manager.form.take() {
                    let done = match &form.editing {
                        None => self.state.table_style_new(form.style.clone()),
                        Some(old) => self.state.table_style_modify(old, form.style.clone()),
                    };
                    match done {
                        Ok(()) => {
                            manager.selected = Some(form.style.name.trim().to_owned());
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

fn body(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    view: &View,
    manager: &mut Manager,
    choice: &mut Option<Choice>,
) {
    // Esc first backs out of the form, and only then closes the dialog.
    if manager.form.is_some()
        && ui
            .ctx()
            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        *choice = Some(Choice::FormCancel);
    }
    let idle = manager.form.is_none();
    egui::ScrollArea::vertical()
        .max_height(LIST_HEIGHT)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.add_enabled_ui(idle, |ui| table(ui, theme, view, manager));
        });
    ui.add_space(8.0);
    form(ui, theme, view, manager, choice);
    if let Some(why) = &manager.problem {
        ui.colored_label(ui.visuals().error_fg_color, why.text());
    }
    ui.add_space(6.0);
    buttons(ui, theme, view, manager, choice);
}

fn table(ui: &mut egui::Ui, theme: &loricad_ui::Theme, view: &View, manager: &mut Manager) {
    egui::Grid::new("table_style_table")
        .num_columns(4)
        .spacing([16.0, 6.0])
        .striped(true)
        .show(ui, |ui| {
            for heading in [
                t!("Name"),
                t!("Text height"),
                t!("Row height"),
                t!("Column width"),
            ] {
                ui.label(egui::RichText::new(heading).color(theme.colors.text_weak));
            }
            ui.end_row();
            for style in &view.styles {
                let on = manager.selected.as_deref() == Some(style.name.as_str());
                let current = style.name == view.current;
                ui.set_min_width(170.0);
                let label = if current {
                    format!("{}  \u{2713}", style.name)
                } else {
                    style.name.clone()
                };
                if ui.selectable_label(on, label).clicked() {
                    manager.selected = Some(style.name.clone());
                    manager.problem = None;
                }
                for size in [style.text_height, style.row_height, style.column_width] {
                    ui.label(egui::RichText::new(format!("{size}")).color(theme.colors.text_weak));
                }
                ui.end_row();
            }
        });
}

/// The fields of a new or changed style. Enter in the name is OK.
fn form(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    view: &View,
    manager: &mut Manager,
    choice: &mut Option<Choice>,
) {
    let Some(form) = manager.form.as_mut() else {
        return;
    };
    let heading = if form.editing.is_some() {
        t!("Modify table style")
    } else {
        t!("New table style")
    };
    ui.label(egui::RichText::new(heading).strong());
    ui.add_space(2.0);
    let mut enter = false;
    // `Standard` keeps its name.
    let fixed_name = form
        .editing
        .as_deref()
        .zip(view.styles.first())
        .is_some_and(|(old, first)| old == first.name);
    egui::Grid::new("table_style_form")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(t!("Name:"));
            ui.add_enabled_ui(!fixed_name, |ui| {
                let name = widgets::text_field(ui, theme, &mut form.style.name, "");
                if form.focus > 0 && !fixed_name {
                    name.request_focus();
                    form.focus -= 1;
                    ui.ctx().request_repaint();
                }
                enter |= name.lost_focus();
            });
            ui.end_row();
            ui.label(t!("Text style:"));
            let shown = view
                .text_styles
                .iter()
                .find(|(id, _)| *id == form.style.text_style)
                .map_or("", |(_, name)| name.as_str());
            widgets::dropdown(ui, theme, "table_style_text", shown, 200.0, |ui| {
                for (id, name) in &view.text_styles {
                    ui.selectable_value(&mut form.style.text_style, *id, name);
                }
            });
            ui.end_row();
            for (label, value) in [
                (t!("Text height:"), &mut form.style.text_height),
                (t!("Row height:"), &mut form.style.row_height),
                (t!("Column width:"), &mut form.style.column_width),
            ] {
                ui.label(label);
                widgets::number_field(ui, theme, value, "", 0.1);
                ui.end_row();
            }
        });
    super::table_style_cells::cell_styles(ui, theme, &mut form.style, &mut form.cell);
    let named = !form.style.name.trim().is_empty();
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
    view: &View,
    manager: &Manager,
    choice: &mut Option<Choice>,
) {
    ui.horizontal(|ui| {
        let idle = manager.form.is_none();
        ui.add_enabled_ui(idle, |ui| {
            let new = widgets::secondary_button(ui, theme, &t!("New..."))
                .on_hover_text(t!("Make a table style, starting from the current one"));
            if new.clicked() {
                *choice = Some(Choice::New);
            }
        });
        let picked = manager.selected.as_deref();
        let is_current = picked == Some(view.current.as_str());
        let is_standard = picked == view.styles.first().map(|s| s.name.as_str());
        ui.add_enabled_ui(idle && picked.is_some(), |ui| {
            let buttons = [
                (
                    t!("Modify..."),
                    t!("Change this style's text and sizes"),
                    Choice::Modify,
                    true,
                ),
                (
                    t!("Set Current"),
                    t!("Make new tables use this style"),
                    Choice::SetCurrent,
                    !is_current,
                ),
                (
                    t!("Delete"),
                    t!("Delete this style (Undo brings it back); tables already made keep their look"),
                    Choice::Delete,
                    !is_standard,
                ),
            ];
            for (text, tip, what, enabled) in buttons {
                let response = ui.add_enabled_ui(enabled, |ui| {
                    widgets::secondary_button(ui, theme, &text).on_hover_text(tip)
                });
                if response.inner.clicked() {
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

#[cfg(test)]
impl LoriCADApp {
    /// For the width tests: the manager with its form for a new style up.
    pub(in crate::app) fn open_table_style_form(&mut self) {
        self.state.command_dialogs.table_styles = Some(Manager {
            selected: None,
            form: Some(Form {
                editing: None,
                focus: 0,
                cell: RowKind::Data,
                style: TableStyle {
                    name: "Bill of materials for the ground floor plan".into(),
                    ..TableStyle::standard()
                },
            }),
            problem: Some(StyleError::Taken("Parts".into())),
        });
    }
}
