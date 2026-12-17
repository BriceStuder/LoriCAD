//! The Array tab: the contextual ribbon tab shown while one associative array
//! is selected whole (`ribbon_def/array.rs`, drawn by `array_tab_ui.rs`).
//!
//! Unlike the Hatch Creation tab it drives no command that is running: the
//! array is there to be edited. Each change is one property set on the
//! array's shape (`loricad_core::array_props`) and the array is laid out
//! again by the `Array` command, as for a grip, in one undo step.

use loricad_core::array::Path;
use loricad_core::array_props::{self, ArrayKind, ArrayProp, PropValue};
use loricad_core::ArrayRecord;

use crate::array_grip::array_set;
use crate::state::AppState;

/// A change made in the tab.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArrayTabEdit {
    pub prop: ArrayProp,
    pub to: PropValue,
}

impl AppState {
    /// The array that is selected, whole and alone.
    pub fn selected_array(&self) -> Option<&ArrayRecord> {
        let doc = &self.docs[self.active];
        doc.session.document().selected_array(&doc.selection)
    }

    /// The kind of the selected array: the Array tab is wanted.
    pub fn array_tab_kind(&self) -> Option<ArrayKind> {
        self.selected_array().map(|a| array_props::kind(&a.shape))
    }

    /// The curve of the selected path array.
    fn selected_array_curve(&self) -> Option<Path> {
        let record = self.selected_array()?;
        self.docs[self.active]
            .session
            .document()
            .array_curve(record)
    }

    /// The value the tab shows for `prop`.
    pub fn array_tab_value(&self, prop: ArrayProp) -> Option<PropValue> {
        let record = self.selected_array()?;
        array_props::value(&record.shape, prop, self.selected_array_curve().as_ref())
    }

    /// Whether the tab can change the array now: no command is running.
    pub fn array_tab_ready(&self) -> bool {
        !self.command_running()
    }

    /// Make `edit` on the selected array. A value the array cannot take (a
    /// count of 0, a polar array going round twice) is said, not applied.
    pub fn array_tab(&mut self, edit: ArrayTabEdit) {
        if !self.array_tab_ready() {
            return;
        }
        let (Some(record), curve) = (self.selected_array(), self.selected_array_curve()) else {
            return;
        };
        let Some(&id) = record.sources.first() else {
            return;
        };
        let Some(shape) = array_props::with(&record.shape, edit.prop, edit.to, curve.as_ref())
        else {
            return;
        };
        if shape == record.shape {
            return;
        }
        self.start_command("Array", move |ed| array_set(ed, id, shape));
    }
}

#[cfg(test)]
mod tests {
    use loricad_commands::Reply;
    use loricad_core::{ArrayShape, Entity, Point};

    use super::*;
    use crate::array_cmd::{array_polar, array_rect};

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn square(state: &mut AppState) {
        state.add_entity(Entity::Rectangle {
            min: p(0.0, 0.0),
            max: p(2.0, 2.0),
        });
        state.select_all();
    }

    /// A square arrayed 3 across and 2 up, 5 apart, and one of its copies
    /// picked, which picks the array.
    fn grid() -> AppState {
        let mut state = AppState::new();
        square(&mut state);
        state.start_command("ARRAYRECT", array_rect);
        state.settle_command();
        for r in [
            Reply::Keyword("COUnt".into()),
            Reply::Number(3.0),
            Reply::Number(2.0),
            Reply::Keyword("Spacing".into()),
            Reply::Number(5.0),
            Reply::Number(5.0),
            Reply::Enter,
        ] {
            state.reply(r);
            state.settle_command();
        }
        pick_the_array(&mut state);
        state
    }

    fn pick_the_array(state: &mut AppState) {
        let source = state.session().document().arrays()[0].sources[0];
        state.click_select(Some(source), false);
    }

    fn count(state: &AppState) -> usize {
        state.session().document().objects().len()
    }

    fn edit(prop: ArrayProp, to: PropValue) -> ArrayTabEdit {
        ArrayTabEdit { prop, to }
    }

    #[test]
    fn an_array_selected_whole_has_the_tab_and_a_single_object_does_not() {
        let mut state = grid();
        assert_eq!(state.array_tab_kind(), Some(ArrayKind::Rectangular));
        assert_eq!(
            state.array_tab_value(ArrayProp::Columns),
            Some(PropValue::Count(3))
        );
        assert_eq!(state.array_tab_value(ArrayProp::Items), None);
        let one = state.session().document().arrays()[0].items[0];
        state.click_select(Some(one), false);
        state.select_ids(state.session().document().arrays()[0].sources.clone(), true);
        assert_eq!(state.array_tab_kind(), None, "a part of the array");
    }

    #[test]
    fn a_count_typed_in_the_tab_lays_the_array_out_again_in_one_undo_step() {
        let mut state = grid();
        assert_eq!(count(&state), 6);
        state.array_tab(edit(ArrayProp::Columns, PropValue::Count(5)));
        state.settle_command();
        assert_eq!(count(&state), 10);
        let ArrayShape::Rectangular { columns, .. } = state.session().document().arrays()[0].shape
        else {
            panic!("rectangular");
        };
        assert_eq!(columns, 5);
        state.undo();
        assert_eq!(count(&state), 6);
    }

    #[test]
    fn a_value_the_array_cannot_take_changes_nothing() {
        let mut state = grid();
        state.array_tab(edit(ArrayProp::Columns, PropValue::Count(0)));
        state.array_tab(edit(ArrayProp::Items, PropValue::Count(4)));
        state.array_tab(edit(ArrayProp::Columns, PropValue::Count(3)));
        state.settle_command();
        assert_eq!(count(&state), 6);
        let columns = state.array_tab_value(ArrayProp::Columns);
        assert_eq!(columns, Some(PropValue::Count(3)));
    }

    #[test]
    fn the_angle_between_polar_items_is_set_from_the_tab() {
        let mut state = AppState::new();
        square(&mut state);
        state.start_command("ARRAYPOLAR", array_polar);
        state.settle_command();
        state.answer_point(p(10.0, 0.0));
        state.settle_command();
        state.reply(Reply::Enter);
        state.settle_command();
        pick_the_array(&mut state);
        assert_eq!(state.array_tab_kind(), Some(ArrayKind::Polar));
        state.array_tab(edit(ArrayProp::Items, PropValue::Count(3)));
        state.settle_command();
        assert_eq!(count(&state), 3);
        state.array_tab(edit(
            ArrayProp::Between,
            PropValue::Angle(std::f64::consts::FRAC_PI_6),
        ));
        state.settle_command();
        let Some(PropValue::Angle(fill)) = state.array_tab_value(ArrayProp::Fill) else {
            panic!("a fill angle");
        };
        assert!((fill - std::f64::consts::FRAC_PI_3).abs() < 1e-9);
    }
}
