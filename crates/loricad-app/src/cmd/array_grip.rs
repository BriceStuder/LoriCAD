//! Editing an associative array by one of its grips (see
//! `loricad_core::array_grip`): a press on the grip of an array selected whole
//! starts this. The base grip moves the array; the others change its shape,
//! with the new layout previewed, and lay it out again. One undo step.

use std::sync::Arc;

use loricad_canvas::GripHit;
use loricad_commands::{Answer, Cancelled, Editor, NumberOptions, PointOptions, SetArrays};
use loricad_core::array::Path;
use loricad_core::array::Placement;
use loricad_core::array_grip::{self, ArrayGripKind};
use loricad_core::array_layout::layout;
use loricad_core::array_props::{self, ArrayProp, PropValue};
use loricad_core::{ArrayRecord, ArrayShape, Entity, EntityId, Point};
use loricad_ui::key;

use crate::array_cmd::ask_count;
use crate::array_make::{fits, make, read_source, Source, PREVIEW_LIMIT};

/// The copies of an array laid out as `items` says, for the preview.
fn copies(objects: &[Entity], items: &[Placement]) -> Vec<Entity> {
    items
        .iter()
        .skip(1)
        .flat_map(|item| objects.iter().map(|e| item.apply(e)))
        .take(PREVIEW_LIMIT)
        .collect()
}

/// The command a press on an array grip starts.
pub(crate) fn array_grip_edit(ed: &mut Editor, hit: GripHit) -> Result<(), Cancelled> {
    let Some(n) = hit.array_grip() else {
        return Ok(());
    };
    let id = hit.id;
    let found = ed.read(move |doc| {
        let record = doc.array_holding(id)?.clone();
        let anchor = doc.array_anchor(&record)?;
        let curve = doc.array_curve(&record);
        Some((record, anchor, curve))
    })?;
    let Some((record, anchor, curve)) = found else {
        return Ok(());
    };
    let Some(grip) = array_grip::grips(&record.shape, anchor, curve.as_ref())
        .get(n)
        .copied()
    else {
        return Ok(());
    };
    let Some(source) = read_source(ed, record.sources.clone())? else {
        return Ok(());
    };
    let objects: Arc<Vec<Entity>> =
        Arc::new(source.objects.iter().map(|(e, _)| e.clone()).collect());
    if grip.kind == ArrayGripKind::Base {
        return move_array(ed, record, anchor);
    }
    let (shape, kind) = (record.shape, grip.kind);
    let shown = Arc::clone(&objects);
    let shown_curve = curve.clone();
    let ghost = move |to: Point| {
        array_grip::dragged(&shape, anchor, kind, to, shown_curve.as_ref())
            .and_then(|s| layout(&s, anchor, shown_curve.as_ref()))
            .map(|items| copies(&shown, &items))
            .unwrap_or_default()
    };
    let options = PointOptions::new(key!("Specify the new position of the grip"))
        .base(grip.at)
        .ghost_existing(ghost);
    let Answer::Value(to) = ed.ask_point(options)? else {
        return Ok(());
    };
    let Some(made) = array_grip::dragged(&shape, anchor, kind, to, curve.as_ref()) else {
        ed.say(key!("The array cannot be laid out there."));
        return Ok(());
    };
    apply(ed, source, record, made, anchor, curve.as_ref())
}

/// Lay the array out again as `made` says, in one undo step; `anchor` and
/// `curve` are those of `record`.
fn apply(
    ed: &mut Editor,
    source: Source,
    record: ArrayRecord,
    made: ArrayShape,
    anchor: Point,
    curve: Option<&Path>,
) -> Result<(), Cancelled> {
    let Some(items) = layout(&made, anchor, curve) else {
        ed.say(key!("The array cannot be laid out there."));
        return Ok(());
    };
    if !fits(ed, &source, items.len()) {
        return Ok(());
    }
    let id = record.id;
    make(ed, source, items, made, Some(record))?;
    // The array stays selected, whole, with its new items.
    let items = ed.read(move |doc| {
        let found = doc.arrays().iter().find(|a| a.id == id);
        found.map(|a| a.items.clone())
    })?;
    if let Some(items) = items {
        ed.select(items);
    }
    Ok(())
}

/// Give the array holding `id` the shape `made`, as the Array tab does.
pub(crate) fn array_set(ed: &mut Editor, id: EntityId, made: ArrayShape) -> Result<(), Cancelled> {
    let found = ed.read(move |doc| {
        let record = doc.array_holding(id)?.clone();
        let anchor = doc.array_anchor(&record)?;
        let curve = doc.array_curve(&record);
        Some((record, anchor, curve))
    })?;
    let Some((record, anchor, curve)) = found else {
        return Ok(());
    };
    let Some(source) = read_source(ed, record.sources.clone())? else {
        return Ok(());
    };
    apply(ed, source, record, made, anchor, curve.as_ref())
}

/// Ask for the value of `prop` of the array holding `id` and lay it out with
/// that, as a grip's menu does.
pub(crate) fn array_specify(
    ed: &mut Editor,
    id: EntityId,
    prop: ArrayProp,
) -> Result<(), Cancelled> {
    let found = ed.read(move |doc| {
        let record = doc.array_holding(id)?.clone();
        let curve = doc.array_curve(&record);
        Some((record, curve))
    })?;
    let Some((record, curve)) = found else {
        return Ok(());
    };
    let Some(current) = array_props::value(&record.shape, prop, curve.as_ref()) else {
        return Ok(());
    };
    let to = match (current, prop) {
        (PropValue::Count(n), ArrayProp::Columns) => {
            PropValue::Count(ask_count(ed, key!("Enter number of columns"), n)?)
        }
        (PropValue::Count(n), ArrayProp::Rows) => {
            PropValue::Count(ask_count(ed, key!("Enter number of rows"), n)?)
        }
        (PropValue::Count(n), _) => {
            PropValue::Count(ask_count(ed, key!("Enter number of items"), n)?)
        }
        (PropValue::Distance(d), _) => PropValue::Distance(
            ed.get_distance(NumberOptions::new(key!("Specify the distance")).default(d))?,
        ),
        (PropValue::Angle(a), _) => PropValue::Angle(
            ed.get_angle(
                NumberOptions::new(key!("Specify the angle between items"))
                    .default(a)
                    .turn(),
            )?,
        ),
        (PropValue::Flag(_), _) => return Ok(()),
    };
    let Some(shape) = array_props::with(&record.shape, prop, to, curve.as_ref()) else {
        ed.say(key!("The array cannot be laid out like that."));
        return Ok(());
    };
    array_set(ed, id, shape)
}

/// Move every object of the array and its record by the distance the base
/// grip is dragged.
fn move_array(ed: &mut Editor, record: ArrayRecord, anchor: Point) -> Result<(), Cancelled> {
    let members: Vec<_> = record
        .sources
        .iter()
        .chain(&record.items)
        .copied()
        .collect();
    let ids = members.clone();
    let shown: Arc<Vec<Entity>> = Arc::new(ed.read(move |doc| {
        let found = ids.iter().filter_map(|id| doc.object(*id));
        found
            .map(|o| o.entity.clone())
            .take(PREVIEW_LIMIT)
            .collect()
    })?);
    let ghost = move |to: Point| {
        let (dx, dy) = (to.x - anchor.x, to.y - anchor.y);
        shown.iter().map(|e| e.translated(dx, dy)).collect()
    };
    let options = PointOptions::new(key!("Specify the new base point"))
        .base(anchor)
        .ghost_existing(ghost);
    let Answer::Value(to) = ed.ask_point(options)? else {
        return Ok(());
    };
    let (dx, dy) = (to.x - anchor.x, to.y - anchor.y);
    if !(dx.is_finite() && dy.is_finite()) || (dx == 0.0 && dy == 0.0) {
        return Ok(());
    }
    ed.transaction("Move array", move |tx| {
        for id in &members {
            tx.modify(*id, |e| e.translated(dx, dy));
        }
        let records = tx
            .document()
            .arrays()
            .iter()
            .map(|a| {
                if a.id == record.id {
                    a.moved(dx, dy)
                } else {
                    a.clone()
                }
            })
            .collect();
        tx.perform(SetArrays::new(records));
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use loricad_commands::Reply;
    use loricad_core::{ArrayShape, EntityId};

    use super::*;
    use crate::array_cmd::array_rect;
    use crate::state::AppState;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    /// A square (2 by 2, from the origin) arrayed 3 across and 2 up, 5 apart.
    fn arrayed() -> AppState {
        let mut state = AppState::new();
        state.add_entity(Entity::Rectangle {
            min: p(0.0, 0.0),
            max: p(2.0, 2.0),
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
        state
    }

    /// Press grip `n` of the array, and drag it to `to`.
    fn drag(state: &mut AppState, n: usize, to: Point) {
        state.select_all();
        let id: EntityId = *state.selection().iter().next().unwrap();
        state.start_grip_edit(vec![GripHit::array(id, n)]);
        state.settle_command();
        state.answer_point(to);
        state.settle_command();
    }

    fn shape(state: &AppState) -> ArrayShape {
        state.session().document().arrays()[0].shape
    }

    fn count(state: &AppState) -> usize {
        state.session().document().objects().len()
    }

    #[test]
    fn dragging_the_column_grip_sets_the_number_of_columns_in_one_undo_step() {
        let mut state = arrayed();
        assert_eq!(count(&state), 6);
        // The anchor is the middle of the square, (1, 1); grip 1 is the last
        // column, at (11, 1). Dragging it to the fifth column's place.
        drag(&mut state, 1, p(21.0, 1.0));
        assert!(matches!(
            shape(&state),
            ArrayShape::Rectangular {
                columns: 5,
                rows: 2,
                ..
            }
        ));
        assert_eq!(count(&state), 10);
        state.undo();
        assert_eq!(count(&state), 6);
        assert!(matches!(
            shape(&state),
            ArrayShape::Rectangular { columns: 3, .. }
        ));
    }

    #[test]
    fn dragging_the_corner_grip_sets_both_counts() {
        let mut state = arrayed();
        // Grip 3 is the far corner, at (11, 6).
        drag(&mut state, 3, p(6.0, 11.0));
        assert!(matches!(
            shape(&state),
            ArrayShape::Rectangular {
                columns: 2,
                rows: 3,
                ..
            }
        ));
        assert_eq!(count(&state), 6);
    }

    #[test]
    fn dragging_the_spacing_grip_moves_the_columns_and_keeps_the_count() {
        let mut state = arrayed();
        // Grip 4 is the second column, at (6, 1): spacing 5 becomes 8.
        drag(&mut state, 4, p(9.0, 1.0));
        let ArrayShape::Rectangular {
            columns,
            column_spacing,
            ..
        } = shape(&state)
        else {
            panic!("rectangular");
        };
        assert_eq!((columns, column_spacing), (3, 8.0));
        let record = &state.session().document().arrays()[0];
        let last = state.session().document().object(record.items[1]).unwrap();
        assert_eq!(last.bounds().min.x, 16.0, "the third column");
    }

    #[test]
    fn dragging_the_base_grip_moves_the_whole_array_and_its_record() {
        let mut state = arrayed();
        let before: Vec<_> = state
            .session()
            .document()
            .objects()
            .iter()
            .map(|o| o.bounds().min)
            .collect();
        drag(&mut state, 0, p(4.0, 1.0));
        let after: Vec<_> = state
            .session()
            .document()
            .objects()
            .iter()
            .map(|o| o.bounds().min)
            .collect();
        for (b, a) in before.iter().zip(&after) {
            assert_eq!((a.x - b.x, a.y - b.y), (3.0, 0.0));
        }
        assert_eq!(state.session().document().arrays().len(), 1);
        state.undo();
        assert_eq!(
            state.session().document().objects()[0].bounds().min,
            before[0]
        );
    }

    #[test]
    fn a_drag_that_cannot_be_laid_out_leaves_the_array_alone() {
        let mut state = arrayed();
        // The spacing grip at the anchor itself would be no distance at all.
        drag(&mut state, 4, p(1.0, 1.0));
        assert_eq!(count(&state), 6);
        assert!(matches!(
            shape(&state),
            ArrayShape::Rectangular {
                column_spacing,
                ..
            } if column_spacing == 5.0
        ));
    }

    /// The square arrayed round (10, 0), six items over a whole turn.
    fn ringed() -> AppState {
        let mut state = AppState::new();
        state.add_entity(Entity::Rectangle {
            min: p(0.0, 0.0),
            max: p(2.0, 2.0),
        });
        state.select_all();
        state.start_command("ARRAYPOLAR", crate::array_cmd::array_polar);
        state.settle_command();
        state.answer_point(p(10.0, 0.0));
        state.settle_command();
        state.reply(Reply::Enter);
        state.settle_command();
        state
    }

    #[test]
    fn dragging_the_items_grip_of_a_polar_array_sets_the_count() {
        let mut state = ringed();
        assert_eq!(count(&state), 6);
        // Grips: base, centre, items (the sixth), angle. Three items are 60
        // degrees apart over 120: drag to the third item's place.
        let to = p(1.0, 1.0).rotated(p(10.0, 0.0), 2.0 * std::f64::consts::FRAC_PI_3);
        drag(&mut state, 2, to);
        let ArrayShape::Polar { items, .. } = shape(&state) else {
            panic!("polar");
        };
        assert_eq!((items, count(&state)), (3, 3));
        state.undo();
        assert_eq!(count(&state), 6);
    }

    #[test]
    fn dragging_the_centre_grip_turns_the_ring_about_the_new_centre() {
        let mut state = ringed();
        drag(&mut state, 1, p(1.0, 11.0));
        let ArrayShape::Polar { center, items, .. } = shape(&state) else {
            panic!("polar");
        };
        assert_eq!((center, items), (p(1.0, 11.0), 6));
        assert_eq!(count(&state), 6);
    }

    /// The unit square arrayed five times along a line 20 long, 5 apart.
    fn along() -> AppState {
        let mut state = AppState::new();
        state.add_entity(Entity::Rectangle {
            min: p(0.0, 0.0),
            max: p(1.0, 1.0),
        });
        state.add_entity(Entity::Line {
            start: p(0.0, 10.0),
            end: p(20.0, 10.0),
        });
        let objects = state.session().document().objects();
        let (square, line) = (objects[0].id, objects[1].id);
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
        state
    }

    #[test]
    fn dragging_the_items_grip_of_a_path_array_sets_the_count() {
        let mut state = along();
        assert_eq!(count(&state), 6, "five squares and the line");
        // Grips: items (at the last square, (20.5, 0.5)), spacing at (5.5, 0.5).
        let square = state.session().document().arrays()[0].sources[0];
        state.click_select(Some(square), false);
        state.start_grip_edit(vec![GripHit::array(square, 0)]);
        state.settle_command();
        state.answer_point(p(10.5, 0.5));
        state.settle_command();
        let ArrayShape::Path { items, .. } = shape(&state) else {
            panic!("path");
        };
        assert_eq!((items, count(&state)), (3, 4));
        state.undo();
        assert_eq!(count(&state), 6);
    }
}
