//! Add Leader and Remove Leader (AutoCAD's `AIMLEADEREDITADD` and
//! `AIMLEADEREDITREMOVE`): more leader lines for a multileader to the same
//! text, or fewer. Each is one undo step.

use loricad_commands::{Answer, Cancelled, Editor, Options, PointOptions};
use loricad_core::mleader::{LeaderRemoval, MLeader};
use loricad_core::{Entity, EntityId};
use loricad_ui::key;

/// A multileader picked by the user, and its id.
fn pick_mleader(ed: &mut Editor) -> Result<(EntityId, MLeader), Cancelled> {
    loop {
        let Answer::Value(p) = ed.ask_object(Options::new(key!("Select a multileader")))? else {
            return Err(Cancelled);
        };
        let id = p.id;
        let found = ed.read(move |doc| match doc.get(id) {
            Some(Entity::MLeader(m)) => Some((**m).clone()),
            _ => None,
        })?;
        match found {
            Some(m) => return Ok((id, m)),
            None => ed.say(key!("That is not a multileader.")),
        }
    }
}

/// Replace multileader `id` with `made`, in one undo step.
fn replace(
    ed: &mut Editor,
    id: EntityId,
    made: MLeader,
    name: &'static str,
) -> Result<(), Cancelled> {
    ed.transaction(name, move |tx| {
        tx.modify(id, |_| Entity::MLeader(Box::new(made.clone())));
        Ok(())
    })
}

/// Add Leader: a multileader, then arrowhead locations, each a new leader
/// line to the same landing, until Enter.
pub fn add_leader(ed: &mut Editor) -> Result<(), Cancelled> {
    let (id, mut made) = pick_mleader(ed)?;
    let mut added = 0;
    loop {
        let shown = made.clone();
        let options = PointOptions::new(key!(
            "Specify leader arrowhead location (Enter to finish)"
        ))
        .ghost(move |at| {
            shown
                .with_leader_added(at)
                .map(|m| Entity::MLeader(Box::new(m)))
                .into_iter()
                .collect()
        });
        match ed.ask_point(options)? {
            Answer::Value(at) => match made.with_leader_added(at) {
                Some(next) => {
                    made = next;
                    added += 1;
                }
                None => ed.say(key!("That point is where the landing starts.")),
            },
            Answer::Enter if added > 0 => break,
            _ => return Err(Cancelled),
        }
    }
    replace(ed, id, made, "Add leader")
}

/// Remove Leader: a multileader, then a click near each leader line to take
/// away, until Enter. The last line stays.
pub fn remove_leader(ed: &mut Editor) -> Result<(), Cancelled> {
    let (id, mut made) = pick_mleader(ed)?;
    if made.lines.len() < 2 {
        ed.say(key!("A multileader needs at least one leader line."));
        return Ok(());
    }
    let mut removed = 0;
    loop {
        let options = PointOptions::new(key!("Click a leader line to remove (Enter to finish)"));
        match ed.ask_point(options)? {
            Answer::Value(at) => {
                let Some((index, _)) = made.nearest_line(at) else {
                    continue;
                };
                match made.with_leader_removed(index) {
                    Ok(next) => {
                        made = next;
                        removed += 1;
                    }
                    Err(LeaderRemoval::Last) => {
                        ed.say(key!("A multileader needs at least one leader line."));
                    }
                    Err(LeaderRemoval::Landing) => {
                        ed.say(key!("The landing leaves that line; remove another one."))
                    }
                    Err(LeaderRemoval::Missing) => {}
                }
            }
            Answer::Enter if removed > 0 => break,
            _ => return Err(Cancelled),
        }
    }
    replace(ed, id, made, "Remove leader")
}

#[cfg(test)]
mod tests {
    use loricad_core::mleader::MLeaderStyle;
    use loricad_core::Point;

    use super::*;
    use crate::state::AppState;

    fn lines_of(state: &AppState, id: EntityId) -> Vec<Vec<Point>> {
        match state.session().document().get(id) {
            Some(Entity::MLeader(m)) => m.lines.clone(),
            _ => panic!("not a multileader"),
        }
    }

    fn with_one(state: &mut AppState) -> EntityId {
        let m = MLeader::build(
            &MLeaderStyle::standard(),
            vec![Point::new(0.0, 0.0), Point::new(10.0, 10.0)],
            "Note",
        )
        .unwrap();
        state.add_entity(Entity::MLeader(Box::new(m)));
        state.session().document().objects()[0].id
    }

    fn pick(state: &mut AppState, id: EntityId, at: Point) {
        state.answer_object(at, Some(id), false);
        state.settle_command();
    }

    fn submit(state: &mut AppState, inputs: &[&str]) {
        for input in inputs {
            state.cmd_submit(input);
            state.settle_command();
        }
    }

    #[test]
    fn add_leader_takes_arrowheads_until_enter_in_one_undo_step() {
        let mut state = AppState::new();
        let id = with_one(&mut state);
        state.start_command("AIMLEADEREDITADD", add_leader);
        state.settle_command();
        pick(&mut state, id, Point::new(5.0, 5.0));
        submit(&mut state, &["0,20", "-5,10", ""]);
        assert!(!state.command_running());
        let lines = lines_of(&state, id);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[1], [Point::new(0.0, 20.0), Point::new(10.0, 10.0)]);
        state.undo();
        assert_eq!(lines_of(&state, id).len(), 1);
    }

    #[test]
    fn enter_with_nothing_added_changes_nothing() {
        let mut state = AppState::new();
        let id = with_one(&mut state);
        state.start_command("AIMLEADEREDITADD", add_leader);
        state.settle_command();
        pick(&mut state, id, Point::new(5.0, 5.0));
        submit(&mut state, &[""]);
        assert_eq!(lines_of(&state, id).len(), 1);
    }

    #[test]
    fn remove_leader_takes_the_line_nearest_the_click_and_keeps_the_last() {
        let mut state = AppState::new();
        let id = with_one(&mut state);
        state.start_command("AIMLEADEREDITADD", add_leader);
        state.settle_command();
        pick(&mut state, id, Point::new(5.0, 5.0));
        submit(&mut state, &["0,20", ""]);
        state.start_command("AIMLEADEREDITREMOVE", remove_leader);
        state.settle_command();
        pick(&mut state, id, Point::new(5.0, 5.0));
        // Near the second line, which runs (0,20) to (10,10).
        submit(&mut state, &["3,17", "", ""]);
        assert!(!state.command_running());
        assert_eq!(
            lines_of(&state, id),
            [vec![Point::new(0.0, 0.0), Point::new(10.0, 10.0)]]
        );
    }

    #[test]
    fn a_multileader_with_one_line_is_refused() {
        let mut state = AppState::new();
        let id = with_one(&mut state);
        state.start_command("AIMLEADEREDITREMOVE", remove_leader);
        state.settle_command();
        pick(&mut state, id, Point::new(5.0, 5.0));
        assert!(!state.command_running());
        assert!(state
            .cmdline
            .log
            .iter()
            .any(|l| l.contains("needs at least one leader line")));
    }
}
