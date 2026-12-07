//! TABLEDIT (and double-clicking a table): change the text of one cell. The
//! cell is the one under the point picked on the table; its words are typed
//! at the command line, which starts with what the cell says now. Editing in
//! place, on the drawing, is not built (see `docs/parking_lot.md`).

use loricad_commands::{Answer, Cancelled, Editor, Options, Picked};
use loricad_core::{Entity, EntityId};
use loricad_ui::key;

const CLEAR: &str = "Clear";

/// The table `id`, if it is one.
fn is_table(ed: &Editor, id: EntityId) -> Result<bool, Cancelled> {
    ed.read(move |doc| matches!(doc.get(id), Some(Entity::Table(_))))
}

/// A cell picked on a table: the table, then the row and column and what
/// the cell says. A point that is on a table but in no cell is said so and
/// ends the command.
pub(crate) fn pick_cell(ed: &mut Editor) -> Result<(EntityId, usize, usize, String), Cancelled> {
    let picked = loop {
        let options = Options::<Picked>::new(key!("Pick a table cell"));
        match ed.ask_object(options)? {
            Answer::Value(p) if is_table(ed, p.id)? => break p,
            Answer::Value(_) => ed.say(key!("That is not a table.")),
            _ => return Err(Cancelled),
        }
    };
    let (id, at) = (picked.id, picked.at);
    let found = ed.read(move |doc| match doc.get(id) {
        Some(Entity::Table(t)) => t
            .cell_at(at)
            .map(|(row, column)| (row, column, t.cell(row, column).unwrap_or("").to_owned())),
        _ => None,
    })?;
    let Some((row, column, current)) = found else {
        ed.say(key!("That point is not in a cell."));
        return Err(Cancelled);
    };
    Ok((id, row, column, current))
}

/// TABLEDIT: a point on a table, then the new words of the cell there (or
/// Clear to empty it). One undo step.
pub fn edit_table_cell(ed: &mut Editor) -> Result<(), Cancelled> {
    let (id, row, column, current) = pick_cell(ed)?;
    let options = Options::<String>::new(key!("Enter cell text"))
        .keyword(CLEAR, "C")
        .default(current.clone());
    let words = match ed.ask_string(options)? {
        Answer::Value(text) => text,
        Answer::Keyword(_) => String::new(),
        Answer::Enter => return Ok(()),
    };
    if words == current {
        return Ok(());
    }
    let edited = ed.read(move |doc| match doc.get(id) {
        Some(Entity::Table(t)) => Some(t.with_cell(row, column, &words)),
        _ => None,
    })?;
    match edited {
        Some(Ok(table)) => ed.transaction("Edit table cell", move |tx| {
            tx.modify(id, |_| Entity::Table(Box::new(table.clone())));
            Ok(())
        }),
        Some(Err(_)) => {
            ed.say(key!(
                "The cell was not changed: its text is too long or has a line break."
            ));
            Ok(())
        }
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use loricad_commands::Reply;
    use loricad_core::{Point, Table, TextStyleId};

    use super::*;
    use crate::state::AppState;

    fn with_table() -> (AppState, EntityId) {
        let mut state = AppState::new();
        let table = Table::new(Point::new(0.0, 0.0), 2, 2, 8.0, 30.0, 2.5, TextStyleId(0));
        state.add_entity(Entity::Table(Box::new(table)));
        let id = state.session().document().objects()[0].id;
        (state, id)
    }

    fn run(state: &mut AppState, answers: &[Reply]) {
        state.start_command("TABLEDIT", edit_table_cell);
        state.settle_command();
        for answer in answers {
            state.reply(answer.clone());
            state.settle_command();
        }
    }

    fn cell(state: &AppState, id: EntityId, row: usize, column: usize) -> String {
        match state.session().document().get(id) {
            Some(Entity::Table(t)) => t.cell(row, column).unwrap().to_owned(),
            _ => panic!("no table"),
        }
    }

    #[test]
    fn the_cell_under_the_pick_takes_the_typed_words() {
        let (mut state, id) = with_table();
        let at = Point::new(40.0, -12.0);
        run(
            &mut state,
            &[
                Reply::Object {
                    id,
                    at,
                    shift: false,
                },
                Reply::Text("Door".into()),
            ],
        );
        assert_eq!(cell(&state, id, 1, 1), "Door");
        assert_eq!(cell(&state, id, 0, 0), "");
    }

    #[test]
    fn clear_empties_the_cell() {
        let (mut state, id) = with_table();
        let at = Point::new(5.0, -2.0);
        run(
            &mut state,
            &[
                Reply::Object {
                    id,
                    at,
                    shift: false,
                },
                Reply::Text("x".into()),
            ],
        );
        assert_eq!(cell(&state, id, 0, 0), "x");
        run(
            &mut state,
            &[
                Reply::Object {
                    id,
                    at,
                    shift: false,
                },
                Reply::Keyword(CLEAR.into()),
            ],
        );
        assert_eq!(cell(&state, id, 0, 0), "");
    }
}
