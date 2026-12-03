//! The parameter or action picked in the Block Editor: what a click picks,
//! the Properties rows that edit it, and Delete.
//!
//! The schema is no object (see `loricad-canvas`'s `dynamic_overlay.rs`), so
//! the pick is kept in the drawing's view (which draws it), not the selection, and a click on an object
//! or on nothing drops it. Every change swaps the whole schema in one undo
//! step (`SetBlockEditorDynamic`); the pick follows the item's id, so it
//! survives a rename and goes with an undo that removes the item.

use eframe::egui::{self, Ui};
use loricad_commands::{SetBlockEditorDynamic, Wording};
use loricad_core::block::{
    ActionEdit, ActionId, DynamicActionKind, DynamicBlock, DynamicItem, DynamicParameterKind,
    ParameterEdit, ParameterId,
};
use loricad_core::Units;
use loricad_ui::i18n::tr;
use loricad_ui::key;
use loricad_ui::Theme;

use crate::attr_rows::cell_combo;
use crate::properties::{self, Unit};
use crate::properties_ui::{row_frame, section, text_cell, type_bar, Edit};
use crate::state::AppState;
use loricad_core::Document;
use rust_i18n::t;

/// A change the Properties panel asks for on the picked item.
#[derive(Clone, Debug, PartialEq)]
pub enum SchemaEdit {
    Parameter(ParameterId, ParameterEdit),
    Action(ActionId, ActionEdit),
}

/// How a row's value is entered.
enum Cell {
    /// Shown, not changed here.
    Fixed(String),
    Text(String),
    /// One of a few, by position.
    Choice(Vec<String>, usize),
}

struct Row {
    label: &'static str,
    cell: Cell,
}

fn yes_no() -> Vec<String> {
    vec![tr(key!("No")).into_owned(), tr(key!("Yes")).into_owned()]
}

fn kind_name(kind: &DynamicParameterKind) -> &'static str {
    match kind {
        DynamicParameterKind::Linear { .. } => key!("Linear"),
        DynamicParameterKind::Rotation { .. } => key!("Rotation"),
        DynamicParameterKind::Flip { .. } => key!("Flip"),
        DynamicParameterKind::Polar { .. } => key!("Polar"),
        DynamicParameterKind::Xy { .. } => key!("XY"),
        DynamicParameterKind::Point { .. } => key!("Point"),
        DynamicParameterKind::Visibility { .. } => key!("Visibility"),
        DynamicParameterKind::Lookup { .. } => key!("Lookup"),
    }
}

fn action_kind_name(kind: &DynamicActionKind) -> &'static str {
    match kind {
        DynamicActionKind::Move { .. } => key!("Move"),
        DynamicActionKind::Stretch { .. } => key!("Stretch"),
        DynamicActionKind::Rotate { .. } => key!("Rotate"),
        DynamicActionKind::Flip { .. } => key!("Flip"),
        DynamicActionKind::Scale { .. } => key!("Scale"),
    }
}

/// The rows of `item`, with the title of the section.
fn rows(
    schema: &DynamicBlock,
    item: DynamicItem,
    units: &Units,
) -> Option<(&'static str, Vec<Row>)> {
    match item {
        DynamicItem::Parameter(id) => {
            let p = schema.parameter(id)?;
            let rows = vec![
                Row {
                    label: key!("Name"),
                    cell: Cell::Text(p.name.clone()),
                },
                Row {
                    label: key!("Label"),
                    cell: Cell::Text(p.label.clone()),
                },
                Row {
                    label: key!("Description"),
                    cell: Cell::Text(p.description.clone()),
                },
                Row {
                    label: key!("Show in Properties"),
                    cell: Cell::Choice(yes_no(), usize::from(p.show)),
                },
                Row {
                    label: key!("Number of grips"),
                    cell: Cell::Choice(vec!["0".into(), "1".into()], usize::from(p.grips.min(1))),
                },
                Row {
                    label: key!("Type"),
                    cell: Cell::Fixed(tr(kind_name(&p.kind)).into_owned()),
                },
            ];
            Some((key!("Parameter"), rows))
        }
        DynamicItem::Action(id) => {
            let a = schema.action(id)?;
            let mut rows = vec![
                Row {
                    label: key!("Name"),
                    cell: Cell::Text(a.name.clone()),
                },
                Row {
                    label: key!("Type"),
                    cell: Cell::Fixed(tr(action_kind_name(&a.kind)).into_owned()),
                },
                Row {
                    label: key!("Parameter"),
                    cell: Cell::Fixed(
                        schema
                            .parameter(a.parameter)
                            .map_or_else(String::new, |p| p.name.clone()),
                    ),
                },
            ];
            if let DynamicActionKind::Move {
                multiplier,
                angle_offset,
                ..
            }
            | DynamicActionKind::Stretch {
                multiplier,
                angle_offset,
                ..
            } = &a.kind
            {
                rows.push(Row {
                    label: key!("Distance multiplier"),
                    cell: Cell::Text(properties::format(units, Unit::Factor, *multiplier)),
                });
                rows.push(Row {
                    label: key!("Angle offset"),
                    cell: Cell::Text(properties::format(
                        units,
                        Unit::Angle,
                        angle_offset.to_degrees(),
                    )),
                });
            }
            Some((key!("Action"), rows))
        }
    }
}

/// The edit a row's new text or choice asks for, `None` when it does not
/// read.
fn edit_of(
    item: DynamicItem,
    row: &str,
    text: &str,
    choice: usize,
    units: &Units,
) -> Option<SchemaEdit> {
    let parameter = |edit| match item {
        DynamicItem::Parameter(id) => Some(SchemaEdit::Parameter(id, edit)),
        DynamicItem::Action(_) => None,
    };
    let action = |edit| match item {
        DynamicItem::Action(id) => Some(SchemaEdit::Action(id, edit)),
        DynamicItem::Parameter(_) => None,
    };
    match row {
        key!("Name") => match item {
            DynamicItem::Parameter(_) => parameter(ParameterEdit::Name(text.to_owned())),
            DynamicItem::Action(_) => action(ActionEdit::Name(text.to_owned())),
        },
        key!("Label") => parameter(ParameterEdit::Label(text.to_owned())),
        key!("Description") => parameter(ParameterEdit::Description(text.to_owned())),
        key!("Show in Properties") => parameter(ParameterEdit::Show(choice == 1)),
        key!("Number of grips") => parameter(ParameterEdit::Grips(u8::from(choice == 1))),
        key!("Distance multiplier") => action(ActionEdit::Multiplier(properties::parse(
            units,
            Unit::Factor,
            text,
        )?)),
        key!("Angle offset") => action(ActionEdit::AngleOffset(
            properties::parse(units, Unit::Angle, text)?.to_radians(),
        )),
        _ => None,
    }
}

/// The section for the picked item, with its rows editable. Returns what the
/// user changed.
pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    schema: &DynamicBlock,
    item: DynamicItem,
    units: &Units,
) -> Option<SchemaEdit> {
    let (_, rows) = rows(schema, item, units)?;
    let mut edit = None;
    for row in &rows {
        let label = tr(row.label);
        let (label_cell, cell) = row_frame(ui, theme, &label);
        let id = egui::Id::new(("property_schema", row.label));
        ui.interact(label_cell, id.with("label"), egui::Sense::hover())
            .on_hover_text(label.as_ref());
        match &row.cell {
            Cell::Fixed(text) => {
                ui.painter().text(
                    cell.left_center() + egui::vec2(8.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    text,
                    egui::FontId::proportional(theme.font_size_body),
                    theme.colors.text_weak,
                );
            }
            Cell::Text(text) => {
                if let Some(typed) = text_cell(ui, theme, cell, id, text) {
                    edit = edit_of(item, row.label, &typed, 0, units).or(edit);
                }
            }
            Cell::Choice(entries, current) => {
                if let Some(i) = cell_combo(
                    ui,
                    theme,
                    id,
                    cell,
                    &entries[*current],
                    entries,
                    Some(*current),
                ) {
                    edit = edit_of(item, row.label, "", i, units).or(edit);
                }
            }
        }
    }
    edit
}

/// The Properties of the parameter or action picked in the Block Editor.
pub fn body(ui: &mut Ui, theme: &Theme, document: &Document, item: DynamicItem) -> Option<Edit> {
    let schema = document.block_editor_dynamic()?;
    let title = match item {
        DynamicItem::Parameter(_) => t!("Parameter"),
        DynamicItem::Action(_) => t!("Action"),
    };
    type_bar(ui, theme, &title, &[], None);
    let units = document.units();
    section(ui, theme, &title, |ui| show(ui, theme, schema, item, units)).map(Edit::Schema)
}

impl AppState {
    /// The picked parameter or action, if the Block Editor is open and still
    /// has it.
    pub fn schema_pick(&self) -> Option<DynamicItem> {
        let doc = &self.docs[self.active];
        let schema = doc.session.document().block_editor_dynamic()?;
        doc.view.schema_pick().filter(|item| schema.contains(*item))
    }

    /// Esc with nothing running: nothing selected, nothing picked.
    pub(crate) fn clear_selection_and_pick(&mut self) {
        let doc = &mut self.docs[self.active];
        doc.selection.clear();
        doc.view.set_schema_pick(None);
    }

    /// A click in the Block Editor: it picks `item` (and leaves the objects
    /// selected unselected), or, hitting an object or nothing, drops the
    /// pick. Ignored while a command runs, which owns the clicks.
    pub fn click_schema(&mut self, item: Option<DynamicItem>) {
        if self.command_running() {
            return;
        }
        let doc = &mut self.docs[self.active];
        match item {
            Some(item) if doc.block_edit.is_some() => {
                doc.view.set_schema_pick(Some(item));
                doc.selection.clear();
            }
            _ => {
                doc.view.set_schema_pick(None);
            }
        }
    }

    /// Erase takes the picked parameter, or action, out of the schema: one
    /// undo step. Deleting a parameter takes its actions too.
    pub fn erase_schema_item(&mut self) -> bool {
        let Some(item) = self.schema_pick() else {
            return false;
        };
        let Some(schema) = self.session().document().block_editor_dynamic() else {
            return false;
        };
        let Some(next) = schema.without(item) else {
            return false;
        };
        let went = schema.actions.len() - next.actions.len();
        let (name, said) = match item {
            DynamicItem::Parameter(_) => ("Erase parameter", key!("Erased 1 parameter")),
            DynamicItem::Action(_) => ("Erase action", key!("Erased 1 action")),
        };
        let next = (!next.parameters.is_empty()).then_some(next);
        self.perform(SetBlockEditorDynamic::new(name, next));
        self.docs[self.active].view.set_schema_pick(None);
        let note = if matches!(item, DynamicItem::Parameter(_)) && went > 0 {
            key!("Erased 1 parameter and its %{actions}")
        } else {
            said
        };
        let actions = crate::text::plural(went, "action");
        self.set_message(Wording::new(note, &[("actions", &actions)]));
        true
    }

    /// Carry out a change the panel asked for on the picked item.
    pub fn apply_schema_edit(&mut self, edit: SchemaEdit) {
        let Some(schema) = self.session().document().block_editor_dynamic() else {
            return;
        };
        let (name, next) = match edit {
            SchemaEdit::Parameter(id, edit) => {
                ("Edit parameter", schema.with_parameter_edit(id, edit))
            }
            SchemaEdit::Action(id, edit) => ("Edit action", schema.with_action_edit(id, edit)),
        };
        match next {
            Some(next) => self.perform(SetBlockEditorDynamic::new(name, Some(next))),
            None => self.set_message(Wording::plain(key!(
                "Not changed: that value is not allowed here, or another one of the block already uses that name."
            ))),
        }
    }
}
