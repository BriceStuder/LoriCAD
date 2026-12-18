//! Carrying the record of an array along when MOVE, ROTATE, SCALE or MIRROR
//! (with the originals erased) change all its objects, so that laying it out
//! again afterwards agrees with what is on the screen (see
//! `loricad_core::array_motion`). An array with only some of its objects
//! changed keeps its record: the changed ones are replaced the next time it
//! is laid out, as an object moved out of an array always has been.

use std::collections::HashSet;

use loricad_commands::{SetArrays, Transaction};
use loricad_core::array_motion::Motion;
use loricad_core::EntityId;

/// In `tx`, give every array whose objects are all among `changed` the
/// record `motion` makes of it.
pub(crate) fn carry_arrays(tx: &mut Transaction, changed: &[EntityId], motion: Motion) {
    let changed: HashSet<EntityId> = changed.iter().copied().collect();
    let document = tx.document();
    let mut any = false;
    let records = document
        .arrays()
        .iter()
        .map(|a| {
            let mut live = (a.sources.iter().chain(&a.items))
                .filter(|id| document.object(**id).is_some())
                .peekable();
            if live.peek().is_some() && live.all(|id| changed.contains(id)) {
                any = true;
                a.carried(motion)
            } else {
                a.clone()
            }
        })
        .collect();
    if any {
        tx.perform(SetArrays::new(records));
    }
}

#[cfg(test)]
mod tests {
    use loricad_commands::Reply;
    use loricad_core::{ArrayShape, Entity, Point};

    use crate::array_cmd::array_polar;
    use crate::modify::{mirror_objects, move_objects};
    use crate::scale_rotate::{rotate_objects, scale_objects};
    use crate::state::AppState;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    /// A square arrayed six times round (10, 0), the whole array selected.
    fn ring() -> AppState {
        let mut state = AppState::new();
        state.add_entity(Entity::Rectangle {
            min: p(0.0, 0.0),
            max: p(2.0, 2.0),
        });
        state.select_all();
        state.start_command("ARRAYPOLAR", array_polar);
        state.settle_command();
        state.answer_point(p(10.0, 0.0));
        state.settle_command();
        state.reply(Reply::Enter);
        state.settle_command();
        let source = state.session().document().arrays()[0].sources[0];
        state.click_select(Some(source), false);
        state
    }

    fn centre(state: &AppState) -> Point {
        let ArrayShape::Polar { center, .. } = state.session().document().arrays()[0].shape else {
            panic!("polar");
        };
        center
    }

    fn close(a: Point, b: Point) -> bool {
        (a.x - b.x).hypot(a.y - b.y) < 1e-9
    }

    #[test]
    fn moving_the_whole_array_moves_its_centre() {
        let mut state = ring();
        state.start_command("MOVE", move_objects);
        state.settle_command();
        state.answer_point(p(0.0, 0.0));
        state.settle_command();
        state.answer_point(p(5.0, 7.0));
        state.settle_command();
        assert!(close(centre(&state), p(15.0, 7.0)));
    }

    #[test]
    fn rotating_scaling_and_mirroring_the_whole_array_carry_its_centre() {
        let mut state = ring();
        state.start_command("ROTATE", rotate_objects);
        state.settle_command();
        state.answer_point(p(0.0, 0.0));
        state.settle_command();
        state.reply(Reply::Number(90f64.to_radians()));
        state.settle_command();
        assert!(close(centre(&state), p(0.0, 10.0)), "{:?}", centre(&state));

        state.start_command("SCALE", scale_objects);
        state.settle_command();
        state.answer_point(p(0.0, 0.0));
        state.settle_command();
        state.reply(Reply::Number(2.0));
        state.settle_command();
        assert!(close(centre(&state), p(0.0, 20.0)), "{:?}", centre(&state));

        state.start_command("MIRROR", mirror_objects);
        state.settle_command();
        state.answer_point(p(0.0, 0.0));
        state.settle_command();
        state.answer_point(p(1.0, 0.0));
        state.settle_command();
        state.reply(Reply::Keyword("Yes".into()));
        state.settle_command();
        assert!(close(centre(&state), p(0.0, -20.0)), "{:?}", centre(&state));
    }

    #[test]
    fn moving_only_part_of_an_array_leaves_its_record_alone() {
        let mut state = ring();
        let item = state.session().document().arrays()[0].items[0];
        state.click_select(Some(item), false);
        state.select_ids([item], false);
        let source = state.session().document().arrays()[0].sources[0];
        state.select_ids([source], true);
        state.start_command("MOVE", move_objects);
        state.settle_command();
        state.answer_point(p(0.0, 0.0));
        state.settle_command();
        state.answer_point(p(5.0, 7.0));
        state.settle_command();
        assert!(close(centre(&state), p(10.0, 0.0)));
    }
}
