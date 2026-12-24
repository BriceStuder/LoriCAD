//! DIMJOGGED: a radius dimension whose line heads for a centre shown
//! elsewhere and jogs on the way. Its points are places to look at, not
//! lengths to type, so the whole command goes without dynamic input
//! and, like the other dimensions, shows itself with no line to the pointer.

use loricad_commands::{Answer, Cancelled, Editor, Options, Picked, PointOptions};
use loricad_core::{Dimension, Entity, Point};
use loricad_ui::key;

use crate::dimension_cmd::style_at;
use crate::draw::add_sized;

fn midway(a: Point, b: Point) -> Point {
    Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
}

/// The point of the circle towards `to`, or `None` at its centre.
fn on_circle(center: Point, radius: f64, to: Point) -> Option<Point> {
    let (dx, dy) = (to.x - center.x, to.y - center.y);
    let length = dx.hypot(dy);
    (length > 1e-9 && radius > 1e-9).then(|| {
        Point::new(
            center.x + dx / length * radius,
            center.y + dy / length * radius,
        )
    })
}

pub fn dim_jogged(ed: &mut Editor) -> Result<(), Cancelled> {
    let (center, radius, near) = loop {
        let options = Options::<Picked>::new(key!("Select arc or circle")).no_dynamic_input();
        let Answer::Value(picked) = ed.ask_object(options)? else {
            return Err(Cancelled);
        };
        let id = picked.id;
        match ed.read(move |doc| doc.get(id).cloned())? {
            Some(Entity::Circle { center, radius } | Entity::Arc { center, radius, .. }) => {
                break (center, radius.abs(), picked.at);
            }
            _ => ed.say(key!("Select an arc or a circle.")),
        }
    };
    let (style, paper_unit) = style_at(ed, near)?;
    let shown = ed.get_point(
        PointOptions::new(key!("Specify center location override")).no_dynamic_input(),
    )?;
    let Some(picked) = on_circle(center, radius, near) else {
        ed.say(key!("Those points make no dimension."));
        return Ok(());
    };
    // The dimension touches the circle towards the place given for its line.
    let touch = move |at: Point| on_circle(center, radius, at).unwrap_or(picked);
    let line_style = style.clone();
    let line_at = ed.get_point(
        PointOptions::new(key!("Specify dimension line location"))
            .no_dynamic_input()
            .ghost(move |at| {
                let chord = touch(at);
                let d = Dimension::jogged(center, chord, shown, midway(chord, shown), &line_style);
                vec![Entity::Dimension(Box::new(d))]
            }),
    )?;
    let chord = touch(line_at);
    let ghost_style = style.clone();
    let jog = ed.get_point(
        PointOptions::new(key!("Specify jog location"))
            .no_dynamic_input()
            .ghost(move |at| {
                let d = Dimension::jogged(center, chord, shown, at, &ghost_style);
                vec![Entity::Dimension(Box::new(d))]
            }),
    )?;
    let dimension = Dimension::jogged(center, chord, shown, jog, &style);
    if dimension.picture().is_empty() {
        ed.say(key!("Those points make no dimension."));
        return Ok(());
    }
    let entity = Entity::Dimension(Box::new(dimension));
    add_sized(ed, entity, "Dimension", paper_unit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;

    #[test]
    fn a_circle_gets_a_jogged_radius_in_one_step() {
        let mut state = AppState::new();
        state.add_entity(Entity::Circle {
            center: Point::new(0.0, 0.0),
            radius: 50.0,
        });
        state.start_command("DIMJOGGED", dim_jogged);
        state.settle_command();
        let quiet = |state: &AppState| state.waiting().is_some_and(|ask| ask.no_dynamic_input);
        assert!(quiet(&state));
        let id = state.session().document().objects()[0].id;
        state.answer_object(Point::new(50.0, 0.0), Some(id), false);
        state.settle_command();
        for input in ["4,30", "0,20", "2,40"] {
            assert!(quiet(&state), "no dynamic input before {input}");
            let base = state.waiting().and_then(|ask| ask.base);
            assert_eq!(base, None, "no line to the pointer before {input}");
            state.cmd_submit(input);
            state.settle_command();
        }
        let dims: Vec<_> = state
            .session()
            .document()
            .objects()
            .iter()
            .filter_map(|o| match &o.entity {
                Entity::Dimension(d) => Some((**d).clone()),
                _ => None,
            })
            .collect();
        assert_eq!(dims.len(), 1);
        assert_eq!(dims[0].label(), "R50.00");
        // It touches the circle towards the place of its line (0,20).
        let touches = dims[0].points()[1];
        assert!(touches.x.abs() < 1e-9 && (touches.y - 50.0).abs() < 1e-9);
        assert_eq!(dims[0].points()[2], Point::new(4.0, 30.0));
        assert_eq!(dims[0].text_pos, None);
        state.undo();
        assert_eq!(state.session().document().objects().len(), 1);
    }
}
