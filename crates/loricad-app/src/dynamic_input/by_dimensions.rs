//! Fields whose meaning comes from the dimensions the prompt declares, rather
//! than from the pointer's offset alone: a circle resized from its edge, a
//! line's end stretched or lengthened from its grip, an arc's lengthened.
use loricad_commands::{DynamicDimensions, Prompt};
use loricad_core::Point;

use super::angles::shown_angle;
use super::arc_length::{self, Turn};
use super::radial::distance;
use super::{anchored, radial, DynamicInputState, Field};
use crate::coordinates::Reading;
use crate::dynamic_settings::DynamicInputSettings;

/// The fields of a prompt with a base point and dimensions on, in Tab order.
pub(super) fn fields(dimensions: DynamicDimensions) -> Option<Vec<Field>> {
    use Field::*;
    Some(match dimensions {
        DynamicDimensions::Polar => vec![Distance, Angle],
        DynamicDimensions::Mirrored => vec![Distance, Length, Angle],
        DynamicDimensions::Radial { .. } => vec![Distance, Stretch],
        // How far the end moves comes first, as in AutoCAD.
        DynamicDimensions::Along { .. } => vec![Stretch, Distance],
        DynamicDimensions::Anchored { .. } => vec![Distance, Angle, Total],
        DynamicDimensions::Arc { .. } => vec![Stretch, Distance, Sweep],
        _ => return None,
    })
}

/// What `field` holds when the dimensions give it a meaning of their own;
/// `None` when it reads the usual way.
pub(super) fn value(
    input: &DynamicInputState,
    field: Field,
    ask: &Prompt,
    settings: &DynamicInputSettings,
    reading: Reading,
) -> Option<Option<f64>> {
    let grip = ask.base?;
    match (ask.dynamic_dimensions, field) {
        (DynamicDimensions::Radial { centre }, Field::Distance | Field::Stretch) => {
            Some(radial::value(input, field, centre, grip, false, reading))
        }
        (DynamicDimensions::Along { anchor }, Field::Distance | Field::Stretch) => {
            Some(radial::value(input, field, anchor, grip, true, reading))
        }
        (
            DynamicDimensions::Arc {
                centre,
                anchor,
                ccw,
            },
            Field::Stretch | Field::Distance | Field::Sweep,
        ) => {
            let turn = Turn {
                centre,
                anchor,
                grip,
                ccw,
            };
            Some(arc_length::value(input, field, &turn, reading))
        }
        (DynamicDimensions::Anchored { anchor }, Field::Total) => {
            // The length the other fields give while they are typed or locked.
            let end = || {
                input
                    .constrained_point(ask, settings, reading)
                    .or(input.cursor)
            };
            Some(anchored::total(input, reading).or_else(|| Some(distance(anchor, end()?))))
        }
        (DynamicDimensions::Anchored { anchor }, Field::Distance | Field::Angle) => {
            // A given length places the end: the grip's fields follow it.
            let total = anchored::total(input, reading)?;
            let typed = input.active == Some(field) && !input.draft.is_empty();
            if field == Field::Angle && (typed || input.locks.contains_key(&field)) {
                return None;
            }
            let at = anchored::point(input, anchor, grip, total, reading);
            Some(at.map(|p| match field {
                Field::Distance => distance(grip, p),
                _ => shown_angle((p.y - grip.y).atan2(p.x - grip.x), ask.turn, reading),
            }))
        }
        _ => None,
    }
}

/// The point the fields give when the dimensions give it a meaning of their
/// own; `None` when it is worked out the usual way.
pub(super) fn point(
    input: &DynamicInputState,
    ask: &Prompt,
    active: Field,
    reading: Reading,
) -> Option<Option<Point>> {
    let grip = ask.base?;
    match (ask.dynamic_dimensions, active) {
        (DynamicDimensions::Radial { centre }, Field::Distance | Field::Stretch) => {
            Some(radial::point(input, centre, grip, false, reading))
        }
        (DynamicDimensions::Along { anchor }, Field::Distance | Field::Stretch) => {
            Some(radial::point(input, anchor, grip, true, reading))
        }
        (
            DynamicDimensions::Arc {
                centre,
                anchor,
                ccw,
            },
            Field::Stretch | Field::Distance | Field::Sweep,
        ) => {
            let turn = Turn {
                centre,
                anchor,
                grip,
                ccw,
            };
            Some(arc_length::point(input, &turn, reading))
        }
        (DynamicDimensions::Anchored { anchor }, _) => {
            let total = anchored::total(input, reading)?;
            Some(anchored::point(input, anchor, grip, total, reading))
        }
        _ => None,
    }
}
