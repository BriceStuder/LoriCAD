//! What the app draws in the slots of the Array tab (`ribbon_def/array.rs`):
//! labelled fields for the counts, distances and angles of the selected array
//! and switches for its flags, as the Hatch Creation tab's (`hatch_tab_ui.rs`,
//! whose helpers these use). A value is typed (Enter or leaving the field
//! applies it) or stepped with the mouse wheel over the field. Nothing changes
//! the drawing here: a change is returned as an [`ArrayTabEdit`].

use eframe::egui::{Id, Ui};
use loricad_core::array::MAX_ITEMS;
use loricad_core::array_props::{ArrayProp, PropValue};
use loricad_ui::Theme;
use rust_i18n::t;

use crate::array_tab::ArrayTabEdit;
use crate::coordinates::Reading;
use crate::hatch_tab_ui::{check, label, number, plain, row_rect, FIELD_W, LABEL_W};
use crate::ribbon_def::array::{
    COLUMNS as ARRAY_COLUMNS, PATH_ITEMS as ARRAY_PATH_ITEMS, RING_ITEMS as ARRAY_RING_ITEMS,
    ROWS as ARRAY_ROWS, SWITCHES as ARRAY_SWITCHES,
};
use crate::state::AppState;

/// A whole number of at least 1, as a count is typed.
pub(crate) fn count(text: &str) -> Option<f64> {
    let value: f64 = text.trim().parse().ok()?;
    (value.fract() == 0.0 && (1.0..=MAX_ITEMS as f64).contains(&value)).then_some(value)
}

/// A distance, which may be negative (rows below, a column to the left).
pub(crate) fn distance(text: &str) -> Option<f64> {
    let value: f64 = text.trim().replace(',', ".").parse().ok()?;
    value.is_finite().then_some(value)
}

pub(crate) fn name(prop: ArrayProp) -> std::borrow::Cow<'static, str> {
    match prop {
        ArrayProp::Columns => t!("Columns"),
        ArrayProp::Items => t!("Items"),
        ArrayProp::Rows => t!("Rows"),
        ArrayProp::ColumnSpacing | ArrayProp::RowSpacing | ArrayProp::Between => t!("Between"),
        ArrayProp::Fill => t!("Fill"),
        ArrayProp::Rotate => t!("Rotate Items"),
        ArrayProp::Align => t!("Align Items"),
        ArrayProp::Divide => t!("Divide"),
        ArrayProp::FillPath => t!("Fill entire path"),
    }
}

/// The properties of a slot, in rows.
fn rows_of(slot: &str, state: &AppState) -> Vec<ArrayProp> {
    use ArrayProp::*;
    match slot {
        ARRAY_COLUMNS => vec![Columns, ColumnSpacing],
        ARRAY_RING_ITEMS => vec![Items, Between, Fill],
        ARRAY_PATH_ITEMS => vec![Items, Between],
        ARRAY_ROWS => vec![Rows, RowSpacing],
        ARRAY_SWITCHES => state
            .selected_array()
            .map(|a| loricad_core::array_props::props(&a.shape))
            .unwrap_or_default()
            .iter()
            .copied()
            .filter(|p| matches!(p, Rotate | Align | Divide))
            .collect(),
        _ => Vec::new(),
    }
}

/// Draw the control of a slot of a contextual tab other than the Block
/// Editor's: the Array tab's, or else the Hatch Creation tab's.
pub fn tab_slot(
    ui: &mut Ui,
    theme: &Theme,
    id: Id,
    slot: &str,
    state: &AppState,
) -> Option<crate::ribbon_slots::SlotEdit> {
    use crate::ribbon_slots::SlotEdit;
    if rows_of(slot, state).is_empty() {
        return crate::hatch_tab_ui::show(ui, theme, id, slot, state).map(SlotEdit::Hatch);
    }
    show(ui, theme, id, slot, state).map(SlotEdit::Array)
}

/// Draw the control of an Array tab slot; returns the change made.
pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    id: Id,
    slot: &str,
    state: &AppState,
) -> Option<ArrayTabEdit> {
    state.selected_array()?;
    if !state.array_tab_ready() {
        ui.disable();
    }
    let reading = state.reading();
    let mut edit = None;
    for (row, prop) in rows_of(slot, state).into_iter().enumerate() {
        let Some(value) = state.array_tab_value(prop) else {
            continue;
        };
        let field = id.with((slot, row));
        let to = match value {
            PropValue::Flag(mut on) => {
                let place = row_rect(ui.max_rect(), row, 0.0, ui.max_rect().width());
                check(ui, place, &mut on, &name(prop)).then_some(PropValue::Flag(on))
            }
            other => {
                label(ui, theme, row, &name(prop));
                let rect = row_rect(ui.max_rect(), row, LABEL_W, FIELD_W);
                number_field(ui, rect, field, other, &reading)
            }
        };
        if let Some(to) = to {
            edit = Some(ArrayTabEdit { prop, to });
        }
    }
    edit
}

/// The field of a count, distance or angle; returns the value typed or stepped.
fn number_field(
    ui: &mut Ui,
    rect: eframe::egui::Rect,
    id: Id,
    value: PropValue,
    reading: &Reading,
) -> Option<PropValue> {
    match value {
        PropValue::Count(n) => {
            let show = |v: f64| format!("{}", v as i64);
            number(ui, rect, id, n as f64, 1.0, &show, &count).map(|v| PropValue::Count(v as usize))
        }
        PropValue::Distance(d) => {
            number(ui, rect, id, d, 1.0, &plain, &distance).map(PropValue::Distance)
        }
        PropValue::Angle(a) => {
            let step = reading.turn("1").unwrap_or(1f64.to_radians());
            let show = |v: f64| reading.show_extent(v);
            let read = |text: &str| reading.turn(text);
            number(ui, rect, id, a, step, &show, &read).map(PropValue::Angle)
        }
        PropValue::Flag(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_is_a_whole_number_from_one() {
        assert_eq!(count("5"), Some(5.0));
        assert_eq!(count(" 12 "), Some(12.0));
        assert_eq!(count("0"), None);
        assert_eq!(count("2.5"), None);
        assert_eq!(count("-3"), None);
        assert_eq!(count("many"), None);
    }

    #[test]
    fn a_distance_may_be_negative_and_takes_a_comma() {
        assert_eq!(distance("-2,5"), Some(-2.5));
        assert_eq!(distance("0"), Some(0.0));
        assert_eq!(distance("inf"), None);
    }
}
