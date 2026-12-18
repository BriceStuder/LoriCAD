//! Carrying the record of an array along when MOVE, ROTATE, SCALE or MIRROR
//! (with the originals erased) change all its objects, so that laying it out
//! again afterwards agrees with what is on the screen (see
//! `loricad_core::array_motion`). An array with only some of its objects
//! changed keeps its record, except that an item changed whole by a move or a
//! turn is remembered as placed where it now is (an override), so that laying
//! the array out again leaves it there. Anything else changed (a source, a
//! part of an item, a scale or a mirror) is replaced the next time it is laid
//! out, as an object moved out of an array always has been.

use std::collections::HashSet;

use loricad_commands::{SetArrays, Transaction};
use loricad_core::array_items::moved_placement;
use loricad_core::array_layout::layout;
use loricad_core::array_motion::Motion;
use loricad_core::{ArrayRecord, Document, EntityId, ItemChange};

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
            } else if let Some(placed) = place_items(document, a, &changed, motion) {
                any = true;
                placed
            } else {
                a.clone()
            }
        })
        .collect();
    if any {
        tx.perform(SetArrays::new(records));
    }
}

/// `record` with each item that is among `changed` whole placed where
/// `motion` takes it; `None` when no item is, or the motion is one a
/// placement cannot hold.
fn place_items(
    document: &Document,
    record: &ArrayRecord,
    changed: &HashSet<EntityId>,
    motion: Motion,
) -> Option<ArrayRecord> {
    if record.sources.iter().any(|id| changed.contains(id)) {
        return None;
    }
    let mut done: Option<ArrayRecord> = None;
    let mut all: Option<Vec<_>> = None;
    for (index, run) in record.item_runs() {
        if !run.iter().all(|id| changed.contains(id)) {
            continue;
        }
        let now = match record.overrides.iter().find(|o| o.index == index) {
            Some(o) => match o.change {
                ItemChange::Placed(p) => p,
                ItemChange::Erased => continue,
            },
            None => {
                let anchor = document.array_anchor(record)?;
                let curve = document.array_curve(record);
                let items = all.get_or_insert(layout(&record.shape, anchor, curve.as_ref())?);
                *items.get(index)?
            }
        };
        let to = moved_placement(now, motion)?;
        done = Some(done.as_ref().unwrap_or(record).with_placed(index, to));
    }
    done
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

    /// Where the turned square `id` has its first corner.
    fn corner(state: &AppState, id: loricad_core::EntityId) -> Point {
        match state.session().document().get(id) {
            Some(Entity::Polyline { points, .. }) => points[0],
            other => panic!("not a polyline: {other:?}"),
        }
    }

    #[test]
    fn an_item_moved_on_its_own_stays_where_it_was_put_until_reset() {
        use crate::array_edit::array_edit;
        let mut state = ring();
        let item = state.session().document().arrays()[0].items[1];
        let before = corner(&state, item);
        state.click_select(None, false);
        state.click_select_one(item, false);
        state.start_command("MOVE", move_objects);
        state.settle_command();
        state.answer_point(p(0.0, 0.0));
        state.settle_command();
        state.answer_point(p(0.0, 3.0));
        state.settle_command();
        let moved = corner(&state, item);
        assert!(close(moved, p(before.x, before.y + 3.0)));
        assert_eq!(state.session().document().arrays()[0].overrides.len(), 1);
        // Laying the array out again leaves it there.
        state.start_command("ARRAYEDIT", array_edit);
        state.settle_command();
        state.answer_object(p(0.0, 0.0), Some(item), false);
        state.settle_command();
        state.reply(Reply::Enter);
        state.settle_command();
        let record = state.session().document().arrays()[0].clone();
        assert_eq!(record.items.len(), 5);
        assert!(record
            .items
            .iter()
            .any(|id| close(corner(&state, *id), moved)));
        // Reset puts it back.
        state.start_command("ARRAYEDIT", array_edit);
        state.settle_command();
        state.answer_object(p(0.0, 0.0), Some(record.items[0]), false);
        state.settle_command();
        state.reply(Reply::Keyword("RESet".into()));
        state.settle_command();
        state.reply(Reply::Enter);
        state.settle_command();
        let record = state.session().document().arrays()[0].clone();
        assert!(record.overrides.is_empty());
        assert!(record
            .items
            .iter()
            .any(|id| close(corner(&state, *id), before)));
    }
}
