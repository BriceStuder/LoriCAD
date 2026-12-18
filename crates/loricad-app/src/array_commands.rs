//! The commands of editing an associative array, for the command table.

use loricad_commands::Command;

use crate::array_edit::array_edit;
use crate::array_source::array_close;
use crate::state::AppState;

pub fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("modify.array_edit", "Edit Array", |s: &mut AppState| {
            s.start_command("ARRAYEDIT", array_edit)
        })
        .checked(|s| s.is_running("ARRAYEDIT"))
        .transparent(),
        Command::new("modify.array_close", "Close Array", |s: &mut AppState| {
            s.start_command("ARRAYCLOSE", array_close)
        })
        .checked(|s| s.is_running("ARRAYCLOSE"))
        .transparent(),
    ]
}
