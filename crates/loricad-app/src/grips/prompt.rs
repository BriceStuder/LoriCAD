//! What a grip edit asks, and the tip that says what a tap of Ctrl does
//! where it switches the edit (see `AppState::cycle_grip_option`).

use loricad_ui::key;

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

/// What a tap of Ctrl leads to, the same choice as the first of the options
/// Ctrl answers: the end of an open polyline lengthens rather than adding a
/// vertex. None where Ctrl does nothing.
pub(super) fn tip(mode: Mode, hot: &[Hot]) -> Option<&'static str> {
    match mode {
        Mode::Stretch if lengthenable(hot) => Some(key!("Tap Ctrl to lengthen")),
        Mode::Stretch if polyline_grip(hot).is_some() => Some(key!("Tap Ctrl to add a vertex")),
        Mode::Lengthen | Mode::AddVertex | Mode::ToArc => Some(key!("Tap Ctrl to stretch")),
        _ => None,
    }
}
