//! `ALIGN`: move, turn and scale objects so a pair of points on them lands on
//! a pair of points where they are wanted. With one pair it is a move; with
//! two the objects are turned so the line between the sources follows the
//! line between the destinations, and scaled to match when asked. Georeferencing
//! a scanned plan to known survey points is this command on the picture.
//! (AutoCAD's third pair works in three dimensions; this is the plane.)

use opendraft_commands::{Answer, Cancelled, Command, Editor, Options, PointOptions, Wording};
use opendraft_core::alignment;
use opendraft_ui::key;

use crate::state::AppState;

/// The command, for the command table.
pub fn commands() -> Vec<Command<AppState>> {
    vec![Command::new("modify.align", "ALIGN", |s: &mut AppState| {
        s.start_command("ALIGN", align)
    })
    .checked(|s| s.is_running("ALIGN"))
    .transparent()]
}

pub(crate) fn align(ed: &mut Editor) -> Result<(), Cancelled> {
    let ids = ed.pickset_or_select(key!("Select objects to align"))?;
    let s1 = ed.get_point(PointOptions::new(key!("Specify first source point")))?;
    let d1 = ed.get_point(PointOptions::new(key!("Specify first destination point")).base(s1))?;
    let second = match ed.ask_point(PointOptions::new(key!(
        "Specify second source point, or press Enter to move"
    )))? {
        Answer::Value(s2) => {
            let d2 =
                ed.get_point(PointOptions::new(key!("Specify second destination point")).base(d1))?;
            Some((s2, d2))
        }
        _ => None,
    };
    let scale = if second.is_some() {
        let options = Options::<String>::new(key!("Scale objects based on alignment points?"))
            .keyword("Yes", "Y")
            .keyword("No", "N")
            .default("No".to_owned());
        ed.get_keyword(options)? == "Yes"
    } else {
        false
    };
    let Some(how) = alignment((s1, d1), second, scale) else {
        ed.say(key!("The two points of a pair must be different."));
        return Ok(());
    };
    let count = ids.len();
    ed.transaction("Align", move |tx| {
        for id in ids {
            tx.modify(id, |entity| how.apply_to(entity));
        }
        Ok(())
    })?;
    ed.say(
        Wording::new(key!("Aligned %{objects}"), &[]).part("objects", crate::text::objects(count)),
    );
    Ok(())
}

#[cfg(test)]
#[path = "align_cmd_tests.rs"]
mod tests;
