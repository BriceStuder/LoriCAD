//! The command table's entries for MVIEW and VPCLIP, the commands that shape
//! layout viewports (see `cmd/vpclip_cmd.rs`), with the ribbon's Polygonal
//! and Object buttons (MVIEW with that option already chosen) and Remove
//! Clipping (VPCLIP's Delete).

use loricad_canvas::Space;
use loricad_commands::Command;
use loricad_ui::key;

use crate::layout_cmd::mview;
use crate::state::AppState;
use crate::vpclip_cmd::{mview_shaped, vpclip, vpclip_delete};

/// MVIEW and VPCLIP, for the command table.
pub fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("layout.mview", "MVIEW", |s: &mut AppState| {
            match s.space() {
                Space::Paper(layout) => s.start_command("MVIEW", move |ed| mview(ed, layout)),
                _ => s.message = key!("MVIEW works in a layout's paper space").to_owned(),
            }
        })
        .checked(|s| s.is_running("MVIEW"))
        .transparent(),
        // The ribbon's Polygonal and Object buttons: MVIEW with that option
        // already chosen.
        Command::new("layout.mview_polygonal", "MVIEW", |s: &mut AppState| {
            shaped_mview(s, true)
        })
        .transparent(),
        Command::new("layout.mview_object", "MVIEW", |s: &mut AppState| {
            shaped_mview(s, false)
        })
        .transparent(),
        Command::new("layout.vpclip", "VPCLIP", |s: &mut AppState| {
            match s.space() {
                Space::Paper(layout) => {
                    let picked = s.target_viewport().map(|(_, v)| v);
                    s.start_command("VPCLIP", move |ed| vpclip(ed, layout, picked));
                }
                _ => s.message = key!("VPCLIP works in a layout's paper space").to_owned(),
            }
        })
        .checked(|s| s.is_running("VPCLIP"))
        .transparent(),
        Command::new(
            "layout.vpclip_delete",
            "VPCLIP",
            |s: &mut AppState| match s.space() {
                Space::Paper(layout) => {
                    let picked = s.target_viewport().map(|(_, v)| v);
                    s.start_command("VPCLIP", move |ed| vpclip_delete(ed, layout, picked));
                }
                _ => s.message = key!("VPCLIP works in a layout's paper space").to_owned(),
            },
        )
        .transparent(),
    ]
}

fn shaped_mview(s: &mut AppState, polygonal: bool) {
    match s.space() {
        Space::Paper(layout) => {
            s.start_command("MVIEW", move |ed| mview_shaped(ed, layout, polygonal))
        }
        _ => s.message = key!("MVIEW works in a layout's paper space").to_owned(),
    }
}
