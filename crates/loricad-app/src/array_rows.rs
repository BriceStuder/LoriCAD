//! The Properties panel's view of a selected array: one object called
//! "Array (path)" with its own rows, instead of its copies as so many
//! separate shapes. Each row is a property of `loricad_core::array_props`, the
//! ones the Array tab shows, and a change is an [`ArrayTabEdit`] carried out
//! by `AppState::array_tab`.

use eframe::egui::Ui;
use loricad_core::array_props::{self, ArrayKind, ArrayProp, PropValue};
use loricad_core::Object;
use loricad_ui::Theme;
use rust_i18n::t;

use crate::array_tab::ArrayTabEdit;
use crate::array_tab_ui::{count, distance, name};
use crate::hatch_tab_ui::plain;
use crate::properties_ui::{flag_cell, row_frame, section, text_cell, type_bar, Edit};
use crate::state::AppState;

/// The panel's body for the array selected whole, or `None` when no array is.
pub(crate) fn body(
    ui: &mut Ui,
    theme: &Theme,
    state: &AppState,
    selected: &[&Object],
) -> Option<Option<Edit>> {
    let kind = state.array_tab_kind()?;
    let title = match kind {
        ArrayKind::Rectangular => t!("Array (rectangular)"),
        ArrayKind::Polar => t!("Array (polar)"),
        ArrayKind::Path => t!("Array (path)"),
    };
    type_bar(ui, theme, &title, &[], None);
    let document = state.docs[state.active].session.document();
    let mut edit = section(ui, theme, &t!("General"), |ui| {
        crate::attr_rows::rows(ui, theme, document, selected)
    })
    .map(|edit| Edit::Attr { edit, kind: None });
    let array = section(ui, theme, &t!("Array"), |ui| rows(ui, theme, state));
    if let Some(array) = array {
        edit = Some(Edit::Array(array));
    }
    Some(edit)
}

/// Rows are named apart here, where the distances share one table.
fn label(prop: ArrayProp) -> std::borrow::Cow<'static, str> {
    match prop {
        ArrayProp::ColumnSpacing => t!("Column spacing"),
        ArrayProp::RowSpacing => t!("Row spacing"),
        _ => name(prop),
    }
}

fn rows(ui: &mut Ui, theme: &Theme, state: &AppState) -> Option<ArrayTabEdit> {
    let record = state.selected_array()?;
    if !state.array_tab_ready() {
        ui.disable();
    }
    let reading = state.reading();
    let mut edit = None;
    for &prop in array_props::props(&record.shape) {
        let Some(value) = state.array_tab_value(prop) else {
            continue;
        };
        let (_, cell) = row_frame(ui, theme, &label(prop));
        let id = ui.scope_id().with(("array_row", prop as u8));
        let to = match value {
            PropValue::Flag(on) => {
                flag_cell(ui, theme, cell, id, Some(on), true).map(PropValue::Flag)
            }
            PropValue::Count(n) => text_cell(ui, theme, cell, id, &n.to_string())
                .and_then(|text| count(&text))
                .map(|v| PropValue::Count(v as usize)),
            PropValue::Distance(d) => text_cell(ui, theme, cell, id, &plain(d))
                .and_then(|text| distance(&text))
                .map(PropValue::Distance),
            PropValue::Angle(a) => text_cell(ui, theme, cell, id, &reading.show_extent(a))
                .and_then(|text| reading.turn(&text))
                .map(PropValue::Angle),
        };
        if let Some(to) = to {
            edit = Some(ArrayTabEdit { prop, to });
        }
    }
    edit
}

#[cfg(test)]
mod tests {
    use loricad_commands::Reply;
    use loricad_core::array_props::ArrayProp;
    use loricad_core::{ArrayShape, Entity, Point};

    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn a_selected_path_array_edits_fill_entire_path_through_the_panel() {
        let mut state = AppState::new();
        state.add_entity(Entity::Rectangle {
            min: p(0.0, 0.0),
            max: p(1.0, 1.0),
        });
        state.add_entity(Entity::Line {
            start: p(0.0, 10.0),
            end: p(20.0, 10.0),
        });
        let (square, line) = {
            let o = state.session().document().objects();
            (o[0].id, o[1].id)
        };
        state.click_select(Some(square), false);
        state.start_command("ARRAYPATH", crate::array_path::array_path);
        state.settle_command();
        state.answer_object(p(1.0, 10.0), Some(line), false);
        state.settle_command();
        for r in [
            Reply::Keyword("Items".into()),
            Reply::Number(5.0),
            Reply::Enter,
            Reply::Enter,
        ] {
            state.reply(r);
            state.settle_command();
        }
        let item = state.session().document().arrays()[0].items[0];
        state.click_select(Some(item), false);
        assert_eq!(state.array_tab_kind(), Some(ArrayKind::Path));
        state.apply_property_edit(Edit::Array(ArrayTabEdit {
            prop: ArrayProp::FillPath,
            to: PropValue::Flag(true),
        }));
        state.settle_command();
        let record = &state.session().document().arrays()[0];
        assert!(matches!(
            record.shape,
            ArrayShape::Path {
                fill_path: true,
                ..
            }
        ));
        assert_eq!(
            state.array_tab_value(ArrayProp::FillPath),
            Some(PropValue::Flag(true))
        );
    }
}
