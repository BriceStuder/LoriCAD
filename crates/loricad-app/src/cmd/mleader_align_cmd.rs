//! MLEADERALIGN (Align on the Leader split): move the text of the chosen
//! multileaders onto a line through the one they align to, along a direction
//! the user gives. Options: spread them evenly (Distribute), or set the
//! distance between them (Specify spacing); the default keeps each where it
//! is along the line. The leaders' tips stay put. One undo step.

use loricad_commands::{Answer, Cancelled, Editor, Options, PointOptions};
use loricad_core::mleader::{align_contents, AlignSpacing, MLeader};
use loricad_core::{Entity, EntityId};
use loricad_ui::key;

const OPTIONS: &str = "Options";
const DISTRIBUTE: &str = "Distribute";
const SPECIFY: &str = "Specify spacing";
const CURRENT: &str = "Use current spacing";

/// The multileaders among `ids`, with their ids.
fn multileaders(ed: &Editor, ids: Vec<EntityId>) -> Result<Vec<(EntityId, MLeader)>, Cancelled> {
    ed.read(move |doc| {
        ids.iter()
            .filter_map(|id| match doc.get(*id) {
                Some(Entity::MLeader(m)) => Some((*id, (**m).clone())),
                _ => None,
            })
            .collect()
    })
}

/// Ask which multileader the rest align to, and how they are spaced: Options
/// asks again, as AutoCAD does.
fn ask_base(
    ed: &mut Editor,
    found: &mut Vec<(EntityId, MLeader)>,
) -> Result<(usize, AlignSpacing), Cancelled> {
    let mut spacing = AlignSpacing::Current;
    loop {
        let options =
            Options::new(key!("Select multileader to align to or [Options]")).keyword(OPTIONS, "O");
        match ed.ask_object(options)? {
            Answer::Value(p) => {
                let id = p.id;
                if let Some(at) = found.iter().position(|(i, _)| *i == id) {
                    return Ok((at, spacing));
                }
                let one = multileaders(ed, vec![id])?;
                match one.into_iter().next() {
                    Some(item) => {
                        found.push(item);
                        return Ok((found.len() - 1, spacing));
                    }
                    None => ed.say(key!("That is not a multileader.")),
                }
            }
            Answer::Keyword(_) => {
                let choice = Options::<String>::new(key!("Enter an option"))
                    .keyword(DISTRIBUTE, "D")
                    .keyword(SPECIFY, "S")
                    .keyword(CURRENT, "U")
                    .default(CURRENT.to_owned());
                match ed.ask_keyword(choice)?.as_deref() {
                    Some(DISTRIBUTE) => spacing = AlignSpacing::Distribute,
                    Some(SPECIFY) => {
                        let gap = ed.get_distance(Options::new(key!("Specify spacing")))?;
                        spacing = AlignSpacing::Fixed(gap.abs());
                    }
                    _ => spacing = AlignSpacing::Current,
                }
            }
            Answer::Enter => return Err(Cancelled),
        }
    }
}

pub fn align_mleaders(ed: &mut Editor) -> Result<(), Cancelled> {
    let ids = ed.pickset_or_select(key!("Select multileaders"))?;
    let mut found = multileaders(ed, ids)?;
    if found.is_empty() {
        ed.say(key!("No multileaders were selected."));
        return Ok(());
    }
    let (base, spacing) = ask_base(ed, &mut found)?;
    let items: Vec<MLeader> = found.iter().map(|(_, m)| m.clone()).collect();
    let from = items[base].landing_end();
    let shown = items.clone();
    let options = PointOptions::new(key!("Specify direction"))
        .base(from)
        .ghost(move |at| {
            let direction = loricad_core::Point::new(at.x - from.x, at.y - from.y);
            align_contents(&shown, base, direction, spacing)
                .into_iter()
                .flatten()
                .map(|m| Entity::MLeader(Box::new(m)))
                .collect()
        });
    let at = ed.get_point(options)?;
    let direction = loricad_core::Point::new(at.x - from.x, at.y - from.y);
    let Some(aligned) = align_contents(&items, base, direction, spacing) else {
        ed.say(key!("That direction has no length."));
        return Ok(());
    };
    let changes: Vec<(EntityId, MLeader)> = found.iter().map(|(id, _)| *id).zip(aligned).collect();
    ed.transaction("Align multileaders", move |tx| {
        for (id, m) in &changes {
            tx.modify(*id, |_| Entity::MLeader(Box::new(m.clone())));
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use loricad_core::mleader::MLeaderStyle;
    use loricad_core::Point;

    use super::*;
    use crate::state::AppState;

    fn add(state: &mut AppState, x: f64, y: f64) -> EntityId {
        let m = MLeader::build(
            &MLeaderStyle::standard(),
            vec![Point::new(x, y), Point::new(x + 10.0, y + 10.0)],
            "N",
        )
        .unwrap();
        state.add_entity(Entity::MLeader(Box::new(m)));
        state.session().document().objects().last().unwrap().id
    }

    fn end_of(state: &AppState, id: EntityId) -> Point {
        match state.session().document().get(id) {
            Some(Entity::MLeader(m)) => m.landing_end(),
            _ => panic!("not a multileader"),
        }
    }

    fn submit(state: &mut AppState, inputs: &[&str]) {
        for input in inputs {
            state.cmd_submit(input);
            state.settle_command();
        }
    }

    #[test]
    fn two_multileaders_align_along_the_direction_in_one_undo_step() {
        let mut state = AppState::new();
        let a = add(&mut state, 0.0, 0.0);
        let b = add(&mut state, 50.0, 30.0);
        state.select_all();
        state.start_command("MLEADERALIGN", align_mleaders);
        state.settle_command();
        state.answer_object(Point::new(5.0, 5.0), Some(a), false);
        state.settle_command();
        // Along X, from the base's own landing.
        let from = end_of(&state, a);
        submit(&mut state, &[&format!("{},{}", from.x + 20.0, from.y)]);
        assert!(!state.command_running());
        assert!((end_of(&state, b).y - from.y).abs() < 1e-9);
        assert!((end_of(&state, a).y - from.y).abs() < 1e-9);
        state.undo();
        assert!((end_of(&state, b).y - from.y).abs() > 1.0);
    }

    #[test]
    fn a_selection_with_no_multileader_is_refused() {
        let mut state = AppState::new();
        state.add_entity(Entity::Circle {
            center: Point::new(0.0, 0.0),
            radius: 5.0,
        });
        state.select_all();
        state.start_command("MLEADERALIGN", align_mleaders);
        state.settle_command();
        assert!(!state.command_running());
        assert!(state
            .cmdline
            .log
            .iter()
            .any(|l| l.contains("No multileaders were selected")));
    }
}
