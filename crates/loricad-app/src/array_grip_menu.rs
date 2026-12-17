//! The menu of an array's grip: hover a grip for a moment and a menu offers
//! what it does besides being dragged (Stretch) and the values it sets, to be
//! typed (`loricad_core::array_grip::menu`), as AutoCAD's multifunctional
//! grips do. The state is here; the drawing of the menu is
//! `app/array_grip_menu.rs`.

use loricad_canvas::GripHit;
use loricad_core::array_grip::{self, GripAction};

use crate::state::AppState;

/// How long a grip is hovered before its menu opens, in seconds.
pub(crate) const DWELL: f64 = 0.6;

/// Where the menu is.
#[derive(Default)]
pub(crate) struct ArrayMenu {
    /// The grip under the pointer and since when.
    pub hover: Option<(GripHit, f64)>,
    /// The grip whose menu is open and where (screen position).
    pub open: Option<(GripHit, (f32, f32))>,
}

impl AppState {
    /// The array grip under the pointer on the last frame.
    pub(crate) fn hovered_array_grip(&self) -> Option<GripHit> {
        let doc = &self.docs[self.active];
        let at = self.pointer.cursor?;
        doc.view
            .array_grip_at(doc.session.document(), &doc.selection, at)
    }

    /// The entries of the menu of `hit`, when it has one.
    pub(crate) fn array_grip_actions(&self, hit: GripHit) -> Vec<GripAction> {
        let doc = &self.docs[self.active];
        let Some((_, grips)) = loricad_canvas::array_grips(doc.session.document(), &doc.selection)
        else {
            return Vec::new();
        };
        let kind = hit.array_grip().and_then(|n| grips.get(n)).map(|g| g.kind);
        let actions = kind.map(array_grip::menu).unwrap_or_default();
        if actions.len() > 1 {
            actions
        } else {
            Vec::new()
        }
    }

    /// Do what a menu entry says to the array whose grip is `hit`.
    pub(crate) fn array_grip_action(&mut self, hit: GripHit, action: GripAction) {
        match action {
            GripAction::Stretch => self.start_grip_edit(vec![hit]),
            GripAction::Specify(prop) => {
                let id = hit.id;
                self.start_command("Array", move |ed| {
                    crate::array_grip::array_specify(ed, id, prop)
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use loricad_commands::Reply;
    use loricad_core::array_props::ArrayProp;
    use loricad_core::{ArrayShape, Entity, Point};

    use super::*;
    use crate::array_cmd::array_rect;

    /// A square arrayed 3 across and 2 up, and its array picked.
    fn grid() -> (AppState, loricad_core::EntityId) {
        let mut state = AppState::new();
        state.add_entity(Entity::Rectangle {
            min: Point::new(0.0, 0.0),
            max: Point::new(2.0, 2.0),
        });
        state.select_all();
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
        let source = state.session().document().arrays()[0].sources[0];
        state.click_select(Some(source), false);
        (state, source)
    }

    #[test]
    fn only_a_grip_that_sets_a_value_has_a_menu() {
        let (state, id) = grid();
        // Grips: base, columns, rows, corner, then the column spacing.
        assert!(state.array_grip_actions(GripHit::array(id, 0)).is_empty());
        assert_eq!(
            state.array_grip_actions(GripHit::array(id, 1)),
            [GripAction::Stretch, GripAction::Specify(ArrayProp::Columns)]
        );
        assert_eq!(state.array_grip_actions(GripHit::array(id, 3)).len(), 3);
        assert!(state.array_grip_actions(GripHit::array(id, 99)).is_empty());
    }

    #[test]
    fn specifying_a_value_from_the_menu_lays_the_array_out_with_it() {
        let (mut state, id) = grid();
        let hit = GripHit::array(id, 1);
        state.array_grip_action(hit, GripAction::Specify(ArrayProp::Columns));
        state.settle_command();
        state.reply(Reply::Number(5.0));
        state.settle_command();
        let ArrayShape::Rectangular { columns, .. } = state.session().document().arrays()[0].shape
        else {
            panic!("rectangular");
        };
        assert_eq!(columns, 5);
        assert_eq!(state.session().document().objects().len(), 10);
        // A distance grip's menu asks for the distance the same way.
        let spacing = GripHit::array(id, 4);
        state.array_grip_action(spacing, GripAction::Specify(ArrayProp::ColumnSpacing));
        state.settle_command();
        state.reply(Reply::Number(7.0));
        state.settle_command();
        let ArrayShape::Rectangular { column_spacing, .. } =
            state.session().document().arrays()[0].shape
        else {
            panic!("rectangular");
        };
        assert_eq!(column_spacing, 7.0);
    }
}
