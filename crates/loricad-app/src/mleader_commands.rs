//! The multileader editing commands' entries for the command table.

use loricad_commands::Command;

use crate::mleader_align_cmd::align_mleaders;
use crate::mleader_edit_cmd::{add_leader, remove_leader};
use crate::state::AppState;

pub fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("annotate.mleader_add", "Add Leader", |s: &mut AppState| {
            s.start_command("AIMLEADEREDITADD", add_leader)
        })
        .checked(|s| s.is_running("AIMLEADEREDITADD"))
        .transparent(),
        Command::new(
            "annotate.mleader_remove",
            "Remove Leader",
            |s: &mut AppState| s.start_command("AIMLEADEREDITREMOVE", remove_leader),
        )
        .checked(|s| s.is_running("AIMLEADEREDITREMOVE"))
        .transparent(),
        Command::new("annotate.mleader_align", "Align", |s: &mut AppState| {
            s.start_command("MLEADERALIGN", align_mleaders)
        })
        .checked(|s| s.is_running("MLEADERALIGN"))
        .transparent(),
    ]
}
