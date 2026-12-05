//! What a grip edit asks, and the tip that says what a tap of Ctrl does
//! where it switches the edit (see `AppState::cycle_grip_option`).

use loricad_ui::key;

use loricad_core::VertexGrip;

use super::{lengthenable, polyline_grip, Hot, Mode};

pub(super) fn message(mode: Mode, copy: bool) -> &'static str {
    match (mode, copy) {
        (Mode::Stretch, false) => key!("Specify stretch point"),
        (Mode::Stretch, true) => key!("Specify stretch point (copy)"),
        (Mode::Lengthen, false) => key!("Specify new end point"),
        (Mode::Lengthen, true) => key!("Specify new end point (copy)"),
        (Mode::AddVertex, _) => key!("Specify new vertex"),
        (Mode::ToArc, _) => key!("Specify a point on the arc"),
        (Mode::Move, false) => key!("Specify move point"),
        (Mode::Move, true) => key!("Specify move point (copy)"),
        (Mode::Rotate, false) => key!("Specify rotation angle"),
        (Mode::Rotate, true) => key!("Specify rotation angle (copy)"),
        (Mode::Scale, false) => key!("Specify scale factor"),
        (Mode::Scale, true) => key!("Specify scale factor (copy)"),
        (Mode::Mirror, false) => key!("Specify second point of mirror line"),
        (Mode::Mirror, true) => key!("Specify second point of mirror line (copy)"),
    }
}

/// What Delete does to a polyline's grip (see `keys.rs`).
#[derive(Clone, Copy, PartialEq)]
enum Delete {
    Nothing,
    Remove,
    Straighten,
}

/// What a tap of Ctrl leads to, the same choice as the first of the options
/// Ctrl answers (the end of an open polyline lengthens rather than adding a
/// vertex), and what Delete does. None where neither key does anything.
pub(super) fn tip(mode: Mode, hot: &[Hot]) -> Option<&'static str> {
    let grip = polyline_grip(hot);
    let delete = match (mode, grip) {
        (Mode::Stretch | Mode::Lengthen, Some(VertexGrip::Vertex(_))) => Delete::Remove,
        (Mode::Stretch | Mode::Lengthen, Some(VertexGrip::Segment { arc: true, .. })) => {
            Delete::Straighten
        }
        _ => Delete::Nothing,
    };
    Some(match (mode, delete) {
        (Mode::Stretch, Delete::Remove) if lengthenable(hot) => {
            key!("Ctrl/Del: lengthen/remove vertex")
        }
        (Mode::Stretch, _) if lengthenable(hot) => key!("Ctrl: lengthen"),
        (Mode::Stretch, Delete::Remove) => key!("Ctrl/Del: add/remove vertex"),
        (Mode::Stretch, Delete::Straighten) => key!("Ctrl/Del: add vertex/straighten"),
        (Mode::Stretch, _) if grip.is_some() => key!("Ctrl: add vertex"),
        (Mode::Lengthen, Delete::Remove) => key!("Ctrl/Del: stretch/remove vertex"),
        (Mode::Lengthen | Mode::AddVertex | Mode::ToArc, _) => key!("Ctrl: stretch"),
        _ => return None,
    })
}
