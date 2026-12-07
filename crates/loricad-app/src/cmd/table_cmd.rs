//! TABLE: the number of columns and rows, the width of a column and the
//! height of a row, then the top left corner. One undo step. The cells are
//! empty; editing them, and a Table Style, are not built yet (see
//! `docs/parking_lot.md`).

use loricad_commands::{Cancelled, Editor, NumberOptions, PointOptions, Wording};
use loricad_core::table::{MAX_COLUMNS, MAX_ROWS};
use loricad_core::{Entity, Point, Table};
use loricad_ui::key;

use crate::draw::add;

const COLUMNS: usize = 4;
const ROWS: usize = 4;
const COLUMN_WIDTH: f64 = 30.0;
const ROW_HEIGHT: f64 = 8.0;
const TEXT_HEIGHT: f64 = 2.5;

/// A whole number from `1` to `most`, asked until one is typed.
fn ask_count(
    ed: &Editor,
    prompt: &'static str,
    default: usize,
    most: usize,
) -> Result<usize, Cancelled> {
    loop {
        let typed = ed.get_number(NumberOptions::new(prompt).default(default as f64))?;
        let whole = typed.round();
        if (typed - whole).abs() < 1e-9 && (1.0..=most as f64).contains(&whole) {
            return Ok(whole as usize);
        }
        ed.say(Wording::new(
            key!("Requires an integer between %{least} and %{most}."),
            &[("least", &1.to_string()), ("most", &most.to_string())],
        ));
    }
}

/// A size above zero, asked until one is typed.
fn ask_size(ed: &Editor, prompt: &'static str, default: f64) -> Result<f64, Cancelled> {
    loop {
        let typed = ed.get_number(NumberOptions::new(prompt).default(default))?;
        if typed.is_finite() && typed > 0.0 {
            return Ok(typed);
        }
        ed.say(key!("Requires a non-zero value."));
    }
}

/// TABLE: the shape and size, then where it goes. Its text is in the current
/// text style, at a fixed height.
pub fn draw_table(ed: &mut Editor) -> Result<(), Cancelled> {
    let columns = ask_count(ed, key!("Enter number of columns"), COLUMNS, MAX_COLUMNS)?;
    let rows = ask_count(ed, key!("Enter number of rows"), ROWS, MAX_ROWS)?;
    let width = ask_size(ed, key!("Specify column width"), COLUMN_WIDTH)?;
    let height = ask_size(ed, key!("Specify row height"), ROW_HEIGHT)?;
    let style = ed.read(|doc| doc.current_text_style())?;
    let at =
        move |origin: Point| Table::new(origin, rows, columns, height, width, TEXT_HEIGHT, style);
    let origin = ed.get_point(
        PointOptions::new(key!("Specify insertion point"))
            .ghost(move |origin| vec![Entity::Table(Box::new(at(origin)))]),
    )?;
    add(ed, Entity::Table(Box::new(at(origin))), "Table")
}

#[cfg(test)]
mod tests {
    use loricad_commands::Reply;

    use super::*;
    use crate::state::AppState;

    fn run(answers: &[Reply]) -> AppState {
        let mut state = AppState::new();
        state.start_command("TABLE", draw_table);
        state.settle_command();
        for answer in answers {
            state.reply(answer.clone());
            state.settle_command();
        }
        state
    }

    #[test]
    fn the_shape_the_sizes_and_a_corner_make_one_table() {
        let state = run(&[
            Reply::Number(3.0),
            Reply::Number(2.0),
            Reply::Number(20.0),
            Reply::Number(5.0),
            Reply::Point(Point::new(10.0, 40.0)),
        ]);
        let objects = state.session().document().objects();
        assert_eq!(objects.len(), 1);
        let Entity::Table(t) = &objects[0].entity else {
            panic!("not a table");
        };
        assert_eq!((t.columns.len(), t.rows.len()), (3, 2));
        assert_eq!(t.columns[0], 20.0);
        assert_eq!(t.rows[0], 5.0);
        assert_eq!(t.origin, Point::new(10.0, 40.0));
    }

    #[test]
    fn a_count_that_is_not_a_whole_number_is_asked_again() {
        let state = run(&[Reply::Number(2.5), Reply::Number(0.0)]);
        assert!(state.session().document().objects().is_empty());
        assert!(state.command_running());
    }
}
