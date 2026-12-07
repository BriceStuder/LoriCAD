//! TABLEDIT (and double-clicking a table): change the text of one cell. The
//! cell is the one under the point picked on the table; its words are typed
//! in the single-line text editor opened on the cell, where the cell's text
//! is drawn (the rest of the table stays). Enter accepts, Esc cancels, and
//! an emptied cell is cleared.

use loricad_commands::{Answer, Cancelled, Editor, Options, Picked};
use loricad_core::{Entity, EntityId, SingleLineText};
use loricad_ui::key;

/// The table `id`, if it is one.
fn is_table(ed: &Editor, id: EntityId) -> Result<bool, Cancelled> {
    ed.read(move |doc| matches!(doc.get(id), Some(Entity::Table(_))))
}

/// A cell picked on a table, asking `prompt`: the table, then the row and column and what
/// the cell says. A point that is on a table but in no cell is said so and
/// ends the command.
pub(crate) fn pick_cell(
    ed: &mut Editor,
    prompt: &'static str,
) -> Result<(EntityId, usize, usize, String), Cancelled> {
    let picked = loop {
        let options = Options::<Picked>::new(prompt);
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

/// TABLEDIT: a point on a table, then the new words of the cell there,
/// typed over the cell. One undo step.
pub fn edit_table_cell(ed: &mut Editor) -> Result<(), Cancelled> {
    let (id, row, column, _) = pick_cell(ed, key!("Pick a table cell"))?;
    // A merged block is edited through its top left cell, which holds its words.
    let (row, column, current) = ed.read(move |doc| match doc.get(id) {
        Some(Entity::Table(t)) => {
            let (row, column) = t.anchor_of(row, column);
            (row, column, t.cell(row, column).unwrap_or("").to_owned())
        }
        _ => (row, column, String::new()),
    })?;
    let draft = ed.read(move |doc| match doc.get(id) {
        Some(Entity::Table(t)) => t.cell_text(row, column).map(|text| text.projection()),
        _ => None,
    })?;
    let Some(draft) = draft else {
        return Ok(());
    };
    let Some(typed) = ed.edit_cell(id, (row, column), draft)? else {
        return Ok(());
    };
    let words = loricad_core::text::percent_codes(
        &SingleLineText::contents_of_projection(&typed.contents),
        false,
    );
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
    use loricad_commands::{Reply, Wants};
    use loricad_core::{Point, Table, TextStyleId};

    use super::*;
    use crate::mtext_editor::Outcome;
    use crate::state::AppState;

    fn with_table() -> (AppState, EntityId) {
        let mut state = AppState::new();
        let table = Table::new(Point::new(0.0, 0.0), 2, 2, 8.0, 30.0, 2.5, TextStyleId(0));
        state.add_entity(Entity::Table(Box::new(table)));
        let id = state.session().document().objects()[0].id;
        (state, id)
    }

    /// Run TABLEDIT, picking the cell at `at`; the editor is then open.
    fn open(state: &mut AppState, id: EntityId, at: Point) {
        state.start_command("TABLEDIT", edit_table_cell);
        state.settle_command();
        state.reply(Reply::Object {
            id,
            at,
            shift: false,
        });
        state.settle_command();
        let ask = state.waiting().expect("the editor waits");
        assert_eq!(ask.wants, Wants::MTextEditor);
        state.sync_mtext_editor();
        assert!(state.mtext_editing());
    }

    /// Type into the open editor (after what is there), then close it.
    fn type_and_finish(state: &mut AppState, typed: &str, outcome: Outcome) {
        let active = state.active;
        if let Some(editor) = state.docs[active].mtext_editor.as_mut() {
            if !typed.is_empty() {
                editor.insert(typed, 0.0);
            }
        }
        state.finish_mtext_editor(outcome);
        state.settle_command();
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
        open(&mut state, id, Point::new(40.0, -12.0));
        // The editor shows only that cell, drawn where the table draws it.
        let ask = state.waiting().expect("waiting");
        assert_eq!(ask.mtext_cell, Some((1, 1)));
        assert_eq!(ask.mtext_of, Some(id));
        type_and_finish(&mut state, "Door", Outcome::Accept);
        assert_eq!(cell(&state, id, 1, 1), "Door");
        assert_eq!(cell(&state, id, 0, 0), "");
        state.undo();
        assert_eq!(cell(&state, id, 1, 1), "");
    }

    #[test]
    fn deleting_all_the_words_clears_the_cell_and_esc_changes_nothing() {
        let (mut state, id) = with_table();
        let at = Point::new(5.0, -2.0);
        open(&mut state, id, at);
        type_and_finish(&mut state, "x", Outcome::Accept);
        assert_eq!(cell(&state, id, 0, 0), "x");
        open(&mut state, id, at);
        let active = state.active;
        state.docs[active]
            .mtext_editor
            .as_mut()
            .expect("open")
            .backspace(false, 0.0);
        type_and_finish(&mut state, "", Outcome::Accept);
        assert_eq!(cell(&state, id, 0, 0), "");
        open(&mut state, id, at);
        type_and_finish(&mut state, "y", Outcome::Cancel);
        assert_eq!(cell(&state, id, 0, 0), "");
        assert!(!state.command_running());
    }
}
