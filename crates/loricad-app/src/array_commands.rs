//! The commands of editing an associative array, for the command table.

use loricad_commands::Command;

use crate::array_edit::array_edit;
use crate::array_source::array_close;
use crate::array_tab_actions::ArrayTabAction;
use crate::state::AppState;

pub fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("modify.array_edit", "Edit Array", |s: &mut AppState| {
            s.start_command("ARRAYEDIT", array_edit)
        })
        .checked(|s| s.is_running("ARRAYEDIT"))
        .transparent(),
        Command::new("array.edit_source", "Edit Source", |s: &mut AppState| {
            s.array_tab_action(ArrayTabAction::EditSource)
        }),
        Command::new("array.replace_item", "Replace Item", |s: &mut AppState| {
            s.array_tab_action(ArrayTabAction::ReplaceItem)
        }),
        Command::new("array.reset", "Reset Array", |s: &mut AppState| {
            s.array_tab_action(ArrayTabAction::Reset)
        }),
        Command::new("modify.array_close", "Close Array", |s: &mut AppState| {
            s.start_command("ARRAYCLOSE", array_close)
        })
        .checked(|s| s.is_running("ARRAYCLOSE"))
        .transparent(),
    ]
}
