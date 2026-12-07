//! TABLEROW and TABLECOLUMN: add a row or column next to a picked cell, or
//! delete the one it is in. A new row or column is as tall or wide as the
//! one it is added beside, and empty. One undo step each.

use loricad_commands::{Cancelled, Editor, Options};
use loricad_core::table::TableError;
use loricad_core::{Entity, EntityId, Table};
use loricad_ui::key;

use crate::table_edit_cmd::pick_cell;

const ABOVE: &str = "Above";
const BELOW: &str = "Below";
const LEFT: &str = "Left";
const RIGHT: &str = "Right";
const DELETE: &str = "Delete";

/// TABLEROW: a cell, then Above, Below or Delete for its row.
pub fn table_row(ed: &mut Editor) -> Result<(), Cancelled> {
    let (id, row, _, _) = pick_cell(ed, key!("Pick a table cell"))?;
    let options = Options::<String>::new(key!("Enter an option"))
        .keyword(ABOVE, "A")
        .keyword(BELOW, "B")
        .keyword(DELETE, "D")
        .default(BELOW.to_owned());
    let Some(choice) = ed.ask_keyword(options)? else {
        return Ok(());
    };
    change(
        ed,
        id,
        "Table row",
        key!("A table needs at least one row."),
        move |t| match choice.as_str() {
            ABOVE => t.with_row_inserted(row, t.rows[row]),
            BELOW => t.with_row_inserted(row + 1, t.rows[row]),
            _ => t.with_row_removed(row),
        },
    )
}

/// TABLECOLUMN: a cell, then Left, Right or Delete for its column.
pub fn table_column(ed: &mut Editor) -> Result<(), Cancelled> {
    let (id, _, column, _) = pick_cell(ed, key!("Pick a table cell"))?;
    let options = Options::<String>::new(key!("Enter an option"))
        .keyword(LEFT, "L")
        .keyword(RIGHT, "R")
        .keyword(DELETE, "D")
        .default(RIGHT.to_owned());
    let Some(choice) = ed.ask_keyword(options)? else {
        return Ok(());
    };
    change(
        ed,
        id,
        "Table column",
        key!("A table needs at least one column."),
        move |t| match choice.as_str() {
            LEFT => t.with_column_inserted(column, t.columns[column]),
            RIGHT => t.with_column_inserted(column + 1, t.columns[column]),
            _ => t.with_column_removed(column),
        },
    )
}

/// Replace table `id` with what `edit` makes of it, in one step; say why not
/// when it cannot be done.
fn change(
    ed: &mut Editor,
    id: EntityId,
    name: &'static str,
    last: &'static str,
    edit: impl Fn(&Table) -> Result<Table, TableError> + Send + 'static,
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
        Some(Err(_)) => {
            ed.say(last);
            Ok(())
        }
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use loricad_commands::Reply;
    use loricad_core::{Point, TextStyleId};

    use super::*;
    use crate::state::AppState;

    /// A table of two rows (heights 8 and 12) and two columns (30 and 50).
    fn with_table() -> (AppState, EntityId) {
        let mut state = AppState::new();
        let mut table = Table::new(Point::new(0.0, 0.0), 2, 2, 8.0, 30.0, 2.5, TextStyleId(0));
        table.rows[1] = 12.0;
        table.columns[1] = 50.0;
        table.cells = ["a1", "a2", "b1", "b2"].map(String::from).to_vec();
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

    /// Run `command`, picking the cell at `at`, then answering `option`.
    fn run(
        state: &mut AppState,
        id: EntityId,
        name: &str,
        command: fn(&mut Editor) -> Result<(), Cancelled>,
        at: Point,
        option: &str,
    ) {
        state.start_command(name, command);
        state.settle_command();
        state.answer_object(at, Some(id), false);
        state.settle_command();
        state.reply(Reply::Keyword(option.to_owned()));
        state.settle_command();
    }

    #[test]
    fn a_row_is_added_above_or_below_as_tall_as_the_picked_one() {
        let (mut state, id) = with_table();
        // The second row is 12 tall and spans y -8 to -20.
        run(
            &mut state,
            id,
            "TABLEROW",
            table_row,
            Point::new(5.0, -14.0),
            ABOVE,
        );
        let t = table_of(&state);
        assert_eq!(t.rows, [8.0, 12.0, 12.0]);
        assert_eq!(t.cells, ["a1", "a2", "", "", "b1", "b2"]);
        state.undo();
        assert_eq!(table_of(&state).rows, [8.0, 12.0]);
    }

    #[test]
    fn a_column_is_added_beside_or_deleted_with_its_text() {
        let (mut state, id) = with_table();
        // The second column is 50 wide and starts at x 30.
        run(
            &mut state,
            id,
            "TABLECOLUMN",
            table_column,
            Point::new(40.0, -4.0),
            RIGHT,
        );
        let t = table_of(&state);
        assert_eq!(t.columns, [30.0, 50.0, 50.0]);
        assert_eq!(t.cells, ["a1", "a2", "", "b1", "b2", ""]);
        run(
            &mut state,
            id,
            "TABLECOLUMN",
            table_column,
            Point::new(5.0, -4.0),
            DELETE,
        );
        assert_eq!(table_of(&state).cells, ["a2", "", "b2", ""]);
    }

    #[test]
    fn the_only_row_cannot_be_deleted() {
        let (mut state, id) = with_table();
        run(
            &mut state,
            id,
            "TABLEROW",
            table_row,
            Point::new(5.0, -4.0),
            DELETE,
        );
        run(
            &mut state,
            id,
            "TABLEROW",
            table_row,
            Point::new(5.0, -4.0),
            DELETE,
        );
        assert_eq!(table_of(&state).rows.len(), 1);
    }
}
