//! Moving a handle of the picked parameter or action (a line's end, a
//! frame's corner): a press on it asks where it goes, with a picture of the
//! result at the pointer, and the move is one undo step.

use loricad_commands::{Cancelled, Editor, PointOptions};
use loricad_core::block::{DynamicBlock, DynamicItem, DynamicParameterKind, Handle};
use loricad_core::{Entity, Point};
use loricad_ui::key;

use crate::state::AppState;

/// The picture of an item with its handles moved: the lines between them
/// (a rotation's circle, a frame's rectangle), so the pointer shows where it
/// would end up.
fn picture(schema: &DynamicBlock, item: DynamicItem) -> Vec<Entity> {
    let points: Vec<Point> = schema.handles(item).into_iter().map(|(_, p)| p).collect();
    match (item, points.as_slice()) {
        (DynamicItem::Action(_), [a, _, c, _]) => vec![Entity::Rectangle {
            min: Point::new(a.x.min(c.x), a.y.min(c.y)),
            max: Point::new(a.x.max(c.x), a.y.max(c.y)),
        }],
        (DynamicItem::Parameter(id), [a, b]) => match schema.parameter(id).map(|p| &p.kind) {
            Some(DynamicParameterKind::Rotation { .. }) => vec![Entity::Circle {
                center: *a,
                radius: (b.x - a.x).hypot(b.y - a.y),
            }],
            _ => vec![Entity::Line { start: *a, end: *b }],
        },
        (_, [at]) => vec![Entity::Circle {
            center: *at,
            radius: 1.0,
        }],
        _ => Vec::new(),
    }
}

/// Ask where `handle` of `item` goes and move it there: one undo step.
fn move_handle(ed: &mut Editor, item: DynamicItem, handle: Handle) -> Result<(), Cancelled> {
    let schema = crate::dynamic_block_cmd::draft(ed)?;
    let Some((_, from)) = schema.handles(item).into_iter().find(|(h, _)| *h == handle) else {
        return Ok(());
    };
    let preview = schema.clone();
    let ask = PointOptions::new(key!("Specify new location"))
        .base(from)
        .ghost(move |to| {
            preview
                .with_handle_moved(item, handle, to)
                .map_or_else(Vec::new, |moved| picture(&moved, item))
        });
    let to = ed.get_point(ask)?;
    match schema.with_handle_moved(item, handle, to) {
        Some(moved) => crate::dynamic_block_cmd::commit(ed, "Move", moved),
        None => {
            ed.say(key!(
                "Not moved: that would leave it with no length or no area."
            ));
            Ok(())
        }
    }
}

impl AppState {
    /// A handle of the picked item was pressed: ask where it goes.
    pub fn start_schema_move(&mut self, item: DynamicItem, handle: Handle) {
        self.start_command("Move", move |ed| move_handle(ed, item, handle));
    }
}
