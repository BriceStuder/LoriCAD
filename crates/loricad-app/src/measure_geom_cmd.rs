//! RADIUS, ANGLE and ID: the rest of AutoCAD's `MEASUREGEOM` set and `ID`.
//! None changes the drawing. The maths is `loricad_core::measure`; these
//! commands only ask and say, in the drawing's units, on the command line.

use loricad_commands::{
    Answer, Cancelled, Command, Editor, Options, Picked, PointOptions, Wording,
};
use loricad_core::arc;
use loricad_core::measure::{angle_at, lines_angle};
use loricad_core::units::{format_angle, format_length};
use loricad_core::{Ccs, Entity, Point, Units};
use loricad_ui::key;

use crate::draw::line;
use crate::list_cmd::list_objects;
use crate::measure_cmd::{measure_area, measure_distance};
use crate::state::AppState;

fn drawing_units(ed: &Editor) -> Result<Units, Cancelled> {
    ed.read(|doc| *doc.units())
}

/// An angle that is a size (not a direction): written in the drawing's
/// angle format, counted from zero and counter-clockwise whatever the base
/// angle and direction are.
fn format_size(units: &Units, size: f64) -> String {
    let plain = Units {
        base_angle: 0.0,
        clockwise: false,
        ..*units
    };
    format_angle(&plain, size)
}

/// The object a command asked for, until one is picked: `None` on Enter.
/// An object `wanted` says no to is told so, and asked for again.
fn pick<T: Send + 'static>(
    ed: &Editor,
    prompt: &'static str,
    wanted: fn(&Entity, Point) -> Option<T>,
    refusal: &'static str,
) -> Result<Option<T>, Cancelled> {
    loop {
        let picked = match ed.ask_object(Options::<Picked>::new(prompt))? {
            Answer::Value(picked) => picked,
            _ => return Ok(None),
        };
        let found = ed.read(move |doc| doc.get(picked.id).and_then(|e| wanted(e, picked.at)))?;
        match found {
            Some(found) => return Ok(Some(found)),
            None => ed.say(refusal),
        }
    }
}

/// A command that starts `$run` under `$name`, and can start while another
/// runs (starting another command replaces the running one).
macro_rules! inquiry {
    ($id:literal, $label:literal, $name:literal, $run:path) => {
        Command::new($id, $label, |s: &mut AppState| s.start_command($name, $run))
            .checked(|s| s.is_running($name))
            .transparent()
    };
}

/// The inquiry commands: Distance, Area (`measure_cmd`), Radius and Angle
/// (`MEASUREGEOM`), ID Point and List (`list_cmd`).
pub fn commands() -> Vec<Command<AppState>> {
    vec![
        inquiry!("inquiry.distance", "Distance", "DIST", measure_distance),
        inquiry!("inquiry.area", "Area", "AREA", measure_area),
        inquiry!("inquiry.radius", "Radius", "MEASUREGEOM", measure_radius),
        inquiry!("inquiry.angle", "Angle", "MEASUREGEOM", measure_angle),
        inquiry!("inquiry.id", "ID Point", "ID", id_point),
        inquiry!("inquiry.list", "List", "LIST", list_objects),
    ]
}

/// RADIUS: the radius and diameter of a circle or an arc.
pub fn measure_radius(ed: &mut Editor) -> Result<(), Cancelled> {
    let found = pick(
        ed,
        key!("Select arc or circle"),
        |entity, _| match entity {
            Entity::Circle { radius, .. } | Entity::Arc { radius, .. } => Some(radius.abs()),
            _ => None,
        },
        key!("Select an arc or a circle."),
    )?;
    let Some(radius) = found else {
        return Ok(());
    };
    let units = drawing_units(ed)?;
    ed.say(Wording::new(
        key!("Radius = %{radius}"),
        &[("radius", &format_length(&units, radius))],
    ));
    ed.say(Wording::new(
        key!("Diameter = %{diameter}"),
        &[("diameter", &format_length(&units, radius * 2.0))],
    ));
    Ok(())
}

/// What ANGLE took from the first object picked.
enum First {
    /// An arc's own angle.
    Arc(f64),
    /// A circle: its centre and the point picked on it.
    Circle(Point, Point),
    /// A line: its end points and the point picked on it.
    Line(Point, Point, Point),
}

/// ANGLE: the angle of an arc, between two points on a circle, between two
/// lines, or at a vertex between two points (Enter at the first prompt).
pub fn measure_angle(ed: &mut Editor) -> Result<(), Cancelled> {
    let first = pick(
        ed,
        key!("Select arc, circle, line, or press ENTER to specify vertex"),
        |entity, at| match entity {
            Entity::Arc { start, end, .. } => Some(First::Arc(arc::sweep(*start, *end))),
            Entity::Circle { center, .. } => Some(First::Circle(*center, at)),
            Entity::Line { start, end } => Some(First::Line(*start, *end, at)),
            _ => None,
        },
        key!("Select an arc, a circle or a line."),
    )?;
    let angle = match first {
        Some(First::Arc(sweep)) => Some(sweep),
        Some(First::Circle(center, from)) => {
            let to = ed.get_point(key!("Specify second point on circle"))?;
            angle_or_say(ed, angle_at(center, from, to))
        }
        Some(First::Line(start, end, at)) => {
            let second = pick(
                ed,
                key!("Select second line"),
                |entity, at| match entity {
                    Entity::Line { start, end } => Some((*start, *end, at)),
                    _ => None,
                },
                key!("Select a line."),
            )?;
            match second {
                Some(second) => angle_or_say(ed, lines_angle((start, end, at), second)),
                None => return Ok(()),
            }
        }
        None => {
            let vertex = ed.get_point(key!("Specify angle vertex"))?;
            let a = point_from(ed, key!("Specify first point"), vertex, None)?;
            let b = point_from(ed, key!("Specify second point"), vertex, Some(a))?;
            angle_or_say(ed, angle_at(vertex, a, b))
        }
    };
    if let Some(angle) = angle {
        let units = drawing_units(ed)?;
        ed.say(Wording::new(
            key!("Angle = %{angle}"),
            &[("angle", &format_size(&units, angle))],
        ));
    }
    Ok(())
}

/// A point, with a line from `vertex` to it (and one to `also`) shown while
/// it is chosen.
fn point_from(
    ed: &Editor,
    prompt: &'static str,
    vertex: Point,
    also: Option<Point>,
) -> Result<Point, Cancelled> {
    let options = PointOptions::new(prompt)
        .base(vertex)
        .ghost_existing(move |at| {
            let mut lines: Vec<Entity> = also.into_iter().map(|a| line(vertex, a)).collect();
            lines.push(line(vertex, at));
            lines
        });
    match ed.ask_point(options)? {
        Answer::Value(point) => Ok(point),
        _ => Err(Cancelled),
    }
}

/// The angle, or a word that it could not be worked out.
fn angle_or_say(ed: &Editor, angle: Option<f64>) -> Option<f64> {
    if angle.is_none() {
        ed.say(key!(
            "That angle has no size: two of the points are the same."
        ));
    }
    angle
}

/// ID: the coordinates of a point, in the coordinate system in force. The
/// point also becomes the last point, so `@` and `@x,y` start from it.
pub fn id_point(ed: &mut Editor) -> Result<(), Cancelled> {
    let at = ed.get_point(key!("Specify point"))?;
    let (units, frame) = ed.read(|doc| {
        let frame = doc
            .active_ccs_space()
            .and_then(|space| doc.ccs_of(space))
            .unwrap_or(Ccs::WORLD);
        (*doc.units(), frame)
    })?;
    let shown = frame.from_world(at);
    ed.say(Wording::new(
        key!("X = %{x}  Y = %{y}  Z = %{z}"),
        &[
            ("x", &format_length(&units, shown.x)),
            ("y", &format_length(&units, shown.y)),
            ("z", &format_length(&units, 0.0)),
        ],
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;
    use loricad_commands::{SetCcs, SetUnits};
    use loricad_core::CcsSpace;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn said(state: &AppState, text: &str) -> bool {
        state.cmdline.log.iter().any(|l| l.contains(text))
    }

    fn start(state: &mut AppState, command: fn(&mut Editor) -> Result<(), Cancelled>) {
        state.start_command("Test", command);
        state.settle_command();
    }

    fn pick_object(state: &mut AppState, index: usize, at: Point) {
        let id = state.session().document().objects()[index].id;
        state.answer_object(at, Some(id), false);
        state.settle_command();
    }

    fn point(state: &mut AppState, at: Point) {
        state.answer_point(at);
        state.settle_command();
    }

    fn line_entity(a: Point, b: Point) -> Entity {
        Entity::Line { start: a, end: b }
    }

    #[test]
    fn radius_and_diameter_of_a_circle_and_an_arc() {
        let mut state = AppState::new();
        state.add_entity(Entity::Circle {
            center: p(0.0, 0.0),
            radius: 2.5,
        });
        state.add_entity(Entity::Arc {
            center: p(10.0, 0.0),
            radius: 1.0,
            start: 0.0,
            end: 1.0,
        });
        start(&mut state, measure_radius);
        pick_object(&mut state, 0, p(2.5, 0.0));
        assert!(said(&state, "Radius = 2.5000"));
        assert!(said(&state, "Diameter = 5.0000"));
        assert!(!state.command_running());
        start(&mut state, measure_radius);
        pick_object(&mut state, 1, p(11.0, 0.0));
        assert!(said(&state, "Radius = 1.0000"));
    }

    #[test]
    fn radius_asks_again_after_an_object_without_one() {
        let mut state = AppState::new();
        state.add_entity(line_entity(p(0.0, 0.0), p(3.0, 4.0)));
        start(&mut state, measure_radius);
        pick_object(&mut state, 0, p(1.5, 2.0));
        assert!(said(&state, "Select an arc or a circle."));
        assert!(state.command_running());
    }

    #[test]
    fn angle_of_an_arc() {
        let mut state = AppState::new();
        state.add_entity(Entity::Arc {
            center: p(0.0, 0.0),
            radius: 1.0,
            start: 0.0,
            end: std::f64::consts::FRAC_PI_2,
        });
        start(&mut state, measure_angle);
        pick_object(&mut state, 0, p(1.0, 0.0));
        assert!(said(&state, "Angle = 90"));
        assert!(!state.command_running());
    }

    #[test]
    fn angle_between_two_points_on_a_circle() {
        let mut state = AppState::new();
        state.add_entity(Entity::Circle {
            center: p(0.0, 0.0),
            radius: 1.0,
        });
        start(&mut state, measure_angle);
        pick_object(&mut state, 0, p(1.0, 0.0));
        point(&mut state, p(0.0, 1.0));
        assert!(said(&state, "Angle = 90"));
    }

    #[test]
    fn angle_between_two_lines_follows_the_picks() {
        let mut state = AppState::new();
        state.add_entity(line_entity(p(-5.0, 0.0), p(5.0, 0.0)));
        state.add_entity(line_entity(p(-5.0, -5.0), p(5.0, 5.0)));
        start(&mut state, measure_angle);
        pick_object(&mut state, 0, p(2.0, 0.0));
        pick_object(&mut state, 1, p(3.0, 3.0));
        assert!(said(&state, "Angle = 45"));
        start(&mut state, measure_angle);
        pick_object(&mut state, 0, p(-2.0, 0.0));
        pick_object(&mut state, 1, p(3.0, 3.0));
        assert!(said(&state, "Angle = 135"));
    }

    #[test]
    fn angle_at_a_vertex() {
        let mut state = AppState::new();
        start(&mut state, measure_angle);
        state.answer_enter();
        state.settle_command();
        for at in [p(1.0, 1.0), p(5.0, 1.0), p(1.0, 4.0)] {
            point(&mut state, at);
        }
        assert!(said(&state, "Angle = 90"));
        assert!(!state.command_running());
    }

    #[test]
    fn angle_is_not_counted_from_the_base_angle() {
        let mut state = AppState::new();
        state.add_entity(Entity::Circle {
            center: p(0.0, 0.0),
            radius: 1.0,
        });
        start(&mut state, |ed| {
            let units = Units {
                base_angle: std::f64::consts::FRAC_PI_2,
                clockwise: true,
                ..Units::default()
            };
            ed.transaction("UNITS", move |tx| {
                tx.perform(SetUnits::new(units));
                Ok(())
            })
        });
        start(&mut state, measure_angle);
        pick_object(&mut state, 0, p(1.0, 0.0));
        point(&mut state, p(0.0, 1.0));
        assert!(said(&state, "Angle = 90"));
    }

    #[test]
    fn id_says_the_point_in_the_coordinate_system_in_force() {
        let mut state = AppState::new();
        start(&mut state, id_point);
        point(&mut state, p(3.0, -2.0));
        assert!(said(&state, "X = 3.0000  Y = -2.0000  Z = 0.0000"));
        start(&mut state, |ed| {
            let ccs = Ccs::new(p(10.0, 1.0), 0.0);
            ed.transaction("CCS", move |tx| {
                tx.perform(SetCcs::new(CcsSpace::Model, ccs));
                Ok(())
            })
        });
        start(&mut state, id_point);
        point(&mut state, p(13.0, 5.0));
        assert!(said(&state, "X = 3.0000  Y = 4.0000  Z = 0.0000"));
    }
}
