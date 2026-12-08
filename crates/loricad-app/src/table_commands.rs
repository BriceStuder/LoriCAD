//! The TABLE and TABLEDIT commands' entries for the command table.

use loricad_commands::Command;

use crate::state::AppState;
use crate::table_cmd::{draw_table, draw_table_line};
use crate::table_edit_cmd::edit_table_cell;
use crate::table_merge_cmd::{merge_table_cells, unmerge_table_cell};
use crate::table_shape_cmd::{table_column, table_row};

pub fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("annotate.table", "Table", |s: &mut AppState| {
            s.start_command("TABLE", draw_table)
        })
        .checked(|s| s.is_running("TABLE"))
        .transparent(),
        Command::new("annotate.table_line", "-TABLE", |s: &mut AppState| {
            s.start_command("-TABLE", draw_table_line)
        })
        .checked(|s| s.is_running("-TABLE"))
        .transparent(),
        Command::new(
            "annotate.tableedit",
            "Edit Table Cell",
            |s: &mut AppState| s.start_command("TABLEDIT", edit_table_cell),
        )
        .checked(|s| s.is_running("TABLEDIT"))
        .transparent(),
        Command::new("annotate.tablerow", "Table Row", |s: &mut AppState| {
            s.start_command("TABLEROW", table_row)
        })
        .checked(|s| s.is_running("TABLEROW"))
        .transparent(),
        Command::new(
            "annotate.tablecolumn",
            "Table Column",
            |s: &mut AppState| s.start_command("TABLECOLUMN", table_column),
        )
        .checked(|s| s.is_running("TABLECOLUMN"))
        .transparent(),
        Command::new("annotate.tablemerge", "Merge Cells", |s: &mut AppState| {
            s.start_command("TABLEMERGE", merge_table_cells)
        })
        .checked(|s| s.is_running("TABLEMERGE"))
        .transparent(),
        Command::new(
            "annotate.tableunmerge",
            "Unmerge Cells",
            |s: &mut AppState| s.start_command("TABLEUNMERGE", unmerge_table_cell),
        )
        .checked(|s| s.is_running("TABLEUNMERGE"))
        .transparent(),
        Command::new("annotate.tablestyle", "Table Style", |s: &mut AppState| {
            s.command_dialogs.table_styles = Some(Default::default())
        }),
    ]
}
