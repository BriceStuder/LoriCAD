//! TABLE: the Insert Table dialog (a table style, the number of columns and
//! rows, the width of a column and the height of a row, and a point or a
//! window to put it at), and `-TABLE`, which asks the same at the command
//! line. One undo step. The cells are empty.

use loricad_commands::{Cancelled, Editor, NumberOptions, PointOptions, Wording};
use loricad_core::table::{MAX_COLUMNS, MAX_ROWS};
use loricad_core::{Entity, Point, Table, TableInsertDraft, TableStyle};
use loricad_ui::key;

use crate::draw::add;

const COLUMNS: usize = 4;
const ROWS: usize = 4;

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

/// A table of `rows` by `columns` with its top left corner at `origin`, in `style`.
fn table_at(
    style: &TableStyle,
    origin: Point,
    rows: usize,
    columns: usize,
    height: f64,
    width: f64,
) -> Table {
    style.applied_to(&Table::new(
        origin,
        rows,
        columns,
        height,
        width,
        style.text_height,
        style.text_style,
    ))
}

/// TABLE: the Insert Table dialog, then the point or window it asks for. The
/// dialog starts on the current table style and its sizes.
pub fn draw_table(ed: &mut Editor) -> Result<(), Cancelled> {
    let style = ed.read(|doc| doc.current_table_style().clone())?;
    let draft = ed.ask_table_insert(TableInsertDraft {
        style: style.name.clone(),
        window: false,
        columns: COLUMNS,
        column_width: style.column_width,
        rows: ROWS,
        row_height: style.row_height,
    })?;
    let chosen = draft.style.clone();
    let style = ed
        .read(move |doc| doc.table_style(&chosen).cloned())?
        .unwrap_or(style);
    let (rows, columns) = (draft.rows, draft.columns);
    if !draft.window {
        let (width, height) = (draft.column_width, draft.row_height);
        let ghost_style = style.clone();
        let origin = ed.get_point(PointOptions::new(key!("Specify insertion point")).ghost(
            move |origin| {
                let table = table_at(&ghost_style, origin, rows, columns, height, width);
                vec![Entity::Table(Box::new(table))]
            },
        ))?;
        let table = table_at(&style, origin, rows, columns, height, width);
        return add(ed, Entity::Table(Box::new(table)), "Table");
    }
    let first = ed.get_point(PointOptions::new(key!("Specify first corner")))?;
    let second = ed.get_corner(first, PointOptions::new(key!("Specify second corner")))?;
    let (width, height) = ((second.x - first.x).abs(), (second.y - first.y).abs());
    if width <= 0.0 || height <= 0.0 {
        ed.say(key!("The window has no width or no height."));
        return Err(Cancelled);
    }
    let (column_width, row_height) = draft.sizes_in(width, height);
    let origin = Point::new(first.x.min(second.x), first.y.max(second.y));
    let table = table_at(&style, origin, rows, columns, row_height, column_width);
    add(ed, Entity::Table(Box::new(table)), "Table")
}

/// -TABLE: the shape and size, then where it goes. It is in the current
/// table style, with its text style and height, and its sizes are
/// what the width and height prompts start with.
pub fn draw_table_line(ed: &mut Editor) -> Result<(), Cancelled> {
    let style = ed.read(|doc| doc.current_table_style().clone())?;
    let columns = ask_count(ed, key!("Enter number of columns"), COLUMNS, MAX_COLUMNS)?;
    let rows = ask_count(ed, key!("Enter number of rows"), ROWS, MAX_ROWS)?;
    let width = ask_size(ed, key!("Specify column width"), style.column_width)?;
    let height = ask_size(ed, key!("Specify row height"), style.row_height)?;
    let ghost_style = style.clone();
    let origin = ed.get_point(PointOptions::new(key!("Specify insertion point")).ghost(
        move |origin| {
            let table = table_at(&ghost_style, origin, rows, columns, height, width);
            vec![Entity::Table(Box::new(table))]
        },
    ))?;
    let table = table_at(&style, origin, rows, columns, height, width);
    add(ed, Entity::Table(Box::new(table)), "Table")
}

#[cfg(test)]
mod tests {
    use loricad_commands::Reply;

    use super::*;
    use crate::state::AppState;

    fn run(answers: &[Reply]) -> AppState {
        let mut state = AppState::new();
        state.start_command("-TABLE", draw_table_line);
        state.settle_command();
        for answer in answers {
            state.reply(answer.clone());
            state.settle_command();
        }
        state
    }

    fn dialog(window: bool) -> Reply {
        Reply::TableInsert(Box::new(TableInsertDraft {
            style: "Standard".to_owned(),
            window,
            columns: 4,
            column_width: 20.0,
            rows: 2,
            row_height: 5.0,
        }))
    }

    fn one_table(state: &AppState) -> Table {
        let objects = state.session().document().objects();
        assert_eq!(objects.len(), 1);
        let Entity::Table(t) = &objects[0].entity else {
            panic!("not a table");
        };
        (**t).clone()
    }

    #[test]
    fn the_dialog_then_a_point_makes_one_table() {
        let mut state = AppState::new();
        state.start_command("TABLE", draw_table);
        state.settle_command();
        for answer in [dialog(false), Reply::Point(Point::new(10.0, 40.0))] {
            state.reply(answer);
            state.settle_command();
        }
        let t = one_table(&state);
        assert_eq!((t.columns.len(), t.rows.len()), (4, 2));
        assert_eq!((t.columns[0], t.rows[0]), (20.0, 5.0));
        assert_eq!(t.origin, Point::new(10.0, 40.0));
    }

    #[test]
    fn a_window_sets_the_sizes_and_the_top_left_corner() {
        let mut state = AppState::new();
        state.start_command("TABLE", draw_table);
        state.settle_command();
        // The corners are given bottom right first, then top left.
        for answer in [
            dialog(true),
            Reply::Point(Point::new(100.0, 0.0)),
            Reply::Point(Point::new(20.0, 30.0)),
        ] {
            state.reply(answer);
            state.settle_command();
        }
        let t = one_table(&state);
        assert_eq!((t.columns[0], t.rows[0]), (20.0, 15.0));
        assert_eq!(t.origin, Point::new(20.0, 30.0));
    }

    #[test]
    fn a_window_with_no_height_makes_nothing() {
        let mut state = AppState::new();
        state.start_command("TABLE", draw_table);
        state.settle_command();
        for answer in [
            dialog(true),
            Reply::Point(Point::new(0.0, 5.0)),
            Reply::Point(Point::new(50.0, 5.0)),
        ] {
            state.reply(answer);
            state.settle_command();
        }
        assert!(state.session().document().objects().is_empty());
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
    fn a_table_takes_its_text_and_starting_sizes_from_the_current_style() {
        let mut state = AppState::new();
        let style = loricad_core::TableStyle {
            name: "Parts".into(),
            text_height: 5.0,
            row_height: 12.0,
            column_width: 45.0,
            ..loricad_core::TableStyle::standard()
        };
        state.table_style_new(style).unwrap();
        state.table_style_set_current("Parts");
        state.start_command("-TABLE", draw_table_line);
        state.settle_command();
        // Columns and rows typed, the sizes accepted as offered.
        for answer in [
            Reply::Number(2.0),
            Reply::Number(2.0),
            Reply::Enter,
            Reply::Enter,
            Reply::Point(Point::new(0.0, 0.0)),
        ] {
            state.reply(answer);
            state.settle_command();
        }
        let objects = state.session().document().objects();
        let Entity::Table(t) = &objects[0].entity else {
            panic!("not a table");
        };
        assert_eq!((t.text_height, t.columns[0], t.rows[0]), (5.0, 45.0, 12.0));
        assert_eq!(t.style, "Parts");
    }

    #[test]
    fn a_count_that_is_not_a_whole_number_is_asked_again() {
        let state = run(&[Reply::Number(2.5), Reply::Number(0.0)]);
        assert!(state.session().document().objects().is_empty());
        assert!(state.command_running());
    }
}
