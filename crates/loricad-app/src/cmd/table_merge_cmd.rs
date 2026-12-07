//! TABLEMERGE and TABLEUNMERGE: make a block of cells one, or split it
//! again. The words of the merged cells are joined in the top left one. One
//! undo step each.

use loricad_commands::{Cancelled, Editor};
use loricad_core::{Entity, EntityId, Table};
use loricad_ui::key;

use crate::table_edit_cmd::pick_cell;

/// TABLEMERGE: two cells on a table, the corners of the block to merge. A
/// block they cut across is taken in whole.
pub fn merge_table_cells(ed: &mut Editor) -> Result<(), Cancelled> {
    let (id, row, column, _) = pick_cell(ed, key!("Pick the first cell to merge"))?;
    let (other, row2, column2, _) = pick_cell(ed, key!("Pick the opposite cell to merge"))?;
    if other != id {
        ed.say(key!("Both cells must be in the same table."));
        return Err(Cancelled);
    }
    change(ed, id, "Merge table cells", move |t| {
        t.with_merged((row, column), (row2, column2)).map_err(|_| {
            key!("Those cells cannot be merged: a single cell, or the words are too long.")
        })
    })
}

/// TABLEUNMERGE: a cell of a merged block, which is split again.
pub fn unmerge_table_cell(ed: &mut Editor) -> Result<(), Cancelled> {
    let (id, row, column, _) = pick_cell(ed, key!("Pick a merged cell"))?;
    change(ed, id, "Unmerge table cells", move |t| {
        t.with_unmerged(row, column)
            .map_err(|_| key!("That cell is not merged."))
    })
}

/// Replace table `id` with what `edit` makes of it in one undo step, or say
/// why not.
fn change(
    ed: &mut Editor,
    id: EntityId,
    name: &'static str,
    edit: impl Fn(&Table) -> Result<Table, &'static str> + Send + 'static,
) -> Result<(), Cancelled> {
    let made = ed.read(move |doc| match doc.get(id) {
        Some(Entity::Table(t)) => Some(edit(t)),
        _ => None,
    })?;
    match made {
        Some(Ok(table)) => ed.transaction(name, move |tx| {
            tx.modify(id, |_| Entity::Table(Box::new(table.clone())));
            Ok(())
        }),
        Some(Err(why)) => {
            ed.say(why);
            Ok(())
        }
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Point, TextStyleId};

    use super::*;
    use crate::state::AppState;
    use loricad_commands::Reply;

    fn with_table() -> (AppState, EntityId) {
        let mut state = AppState::new();
        let mut table = Table::new(Point::new(0.0, 0.0), 2, 3, 8.0, 30.0, 2.5, TextStyleId(0));
        table.cells[0] = "A".into();
        table.cells[1] = "B".into();
        state.add_entity(Entity::Table(Box::new(table)));
        let id = state.session().document().objects()[0].id;
        (state, id)
    }

    fn table_of(state: &AppState) -> Table {
        match &state.session().document().objects()[0].entity {
            Entity::Table(t) => (**t).clone(),
            _ => panic!("table expected"),
        }
    }

    fn pick(state: &mut AppState, id: EntityId, at: Point) {
        state.reply(Reply::Object {
            id,
            at,
            shift: false,
        });
        state.settle_command();
    }

    #[test]
    fn two_corner_cells_are_merged_and_one_pick_splits_them_again() {
        let (mut state, id) = with_table();
        state.start_command("TABLEMERGE", merge_table_cells);
        state.settle_command();
        pick(&mut state, id, Point::new(5.0, -2.0));
        pick(&mut state, id, Point::new(40.0, -12.0));
        let t = table_of(&state);
        assert_eq!(t.merges.len(), 1);
        assert_eq!((t.merges[0].rows, t.merges[0].columns), (2, 2));
        assert_eq!(t.cell(0, 0), Some("A B"));
        state.undo();
        assert!(table_of(&state).merges.is_empty());
        state.redo();
        state.start_command("TABLEUNMERGE", unmerge_table_cell);
        state.settle_command();
        pick(&mut state, id, Point::new(40.0, -12.0));
        assert!(table_of(&state).merges.is_empty());
        assert_eq!(table_of(&state).cell(0, 0), Some("A B"));
    }

    #[test]
    fn one_cell_twice_or_an_unmerged_cell_changes_nothing() {
        let (mut state, id) = with_table();
        state.start_command("TABLEMERGE", merge_table_cells);
        state.settle_command();
        pick(&mut state, id, Point::new(5.0, -2.0));
        pick(&mut state, id, Point::new(6.0, -3.0));
        assert!(table_of(&state).merges.is_empty());
        state.start_command("TABLEUNMERGE", unmerge_table_cell);
        state.settle_command();
        pick(&mut state, id, Point::new(5.0, -2.0));
        assert!(table_of(&state).merges.is_empty());
        assert!(!state.command_running());
    }
}
