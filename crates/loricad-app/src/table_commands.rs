//! The TABLE and TABLEDIT commands' entries for the command table.

use loricad_commands::Command;

use crate::state::AppState;
use crate::table_cmd::draw_table;
use crate::table_edit_cmd::edit_table_cell;

pub fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("annotate.table", "Table", |s: &mut AppState| {
            s.start_command("TABLE", draw_table)
        })
        .checked(|s| s.is_running("TABLE"))
        .transparent(),
        Command::new(
            "annotate.tableedit",
            "Edit Table Cell",
            |s: &mut AppState| s.start_command("TABLEDIT", edit_table_cell),
        )
        .checked(|s| s.is_running("TABLEDIT"))
        .transparent(),
        Command::new("annotate.tablestyle", "Table Style", |s: &mut AppState| {
            s.command_dialogs.table_styles = Some(Default::default())
        }),
    ]
}
