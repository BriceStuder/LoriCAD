//! The direction of angle 0 in the Units dialog: whether it is one of the four
//! axis directions or an angle of the user's own, and picking it in the
//! drawing. To pick, the dialog steps aside, the drawing asks for two points
//! (with a line following the pointer from the first), and the dialog comes
//! back with the direction from the first to the second. Escape comes back
//! with nothing changed.

use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::{Arc, Mutex};

use loricad_commands::{Cancelled, Editor, Options};
use loricad_core::Point;
use loricad_ui::key;

use crate::state::AppState;

/// The four axis directions of angle 0, X+ Y+ X- Y-, in radians.
pub const AXES: [f64; 4] = [0.0, FRAC_PI_2, 2.0 * FRAC_PI_2, 3.0 * FRAC_PI_2];

/// Where a finished pick leaves its direction, in radians in the world.
pub type DirectionSlot = Arc<Mutex<Option<f64>>>;

/// The direction of angle 0 while the Units dialog is open.
#[derive(Default)]
pub struct Direction {
    /// The angle is the user's own, typed or picked, not an axis.
    pub custom: bool,
    /// The dialog is hidden while the drawing asks for two points.
    pub picking: Option<DirectionSlot>,
}

impl Direction {
    /// How the dialog shows a drawing's angle 0 when it opens: an axis lit,
    /// or the custom angle ticked.
    pub fn of(base_angle: f64) -> Self {
        Self {
            custom: axis(base_angle).is_none(),
            picking: None,
        }
    }
}

/// Which of [`AXES`] an angle is, if any.
pub fn axis(angle: f64) -> Option<usize> {
    let angle = angle.rem_euclid(TAU);
    AXES.iter().position(|a| {
        let gap = (angle - a).abs();
        gap.min(TAU - gap) < 1e-9
    })
}

/// Ask for two points; the direction from the first to the second. The same
/// point twice is told and asked for again.
pub fn ask_direction(ed: &Editor) -> Result<f64, Cancelled> {
    loop {
        let first = ed.get_point(Options::<Point>::new(key!(
            "Specify first point of the angle 0 direction"
        )))?;
        let second = ed.get_point(
            Options::<Point>::new(key!("Specify second point of the angle 0 direction"))
                .base(first),
        )?;
        if first != second {
            return Ok((second.y - first.y).atan2(second.x - first.x));
        }
        ed.say(key!("The two points are the same."));
    }
}

impl AppState {
    /// Hide the Units dialog and ask for the direction of angle 0 in the
    /// drawing.
    pub fn units_dialog_pick_direction(&mut self) {
        if self.command_dialogs.units.is_none() {
            return;
        }
        let slot: DirectionSlot = Arc::default();
        self.command_dialogs.units_direction.picking = Some(Arc::clone(&slot));
        self.start_command("UNITSDIRECTION", move |ed| {
            let angle = ask_direction(ed)?;
            if let Ok(mut place) = slot.lock() {
                *place = Some(angle);
            }
            Ok(())
        });
    }

    /// Bring the Units dialog back once the pick has ended, with the custom
    /// angle ticked and set if there was one. Called after the running
    /// command is polled, and by the dialog's own frame in case the command
    /// was replaced.
    pub(crate) fn take_direction_pick(&mut self) {
        if self.runner.is_some() {
            return;
        }
        let Some(slot) = self.command_dialogs.units_direction.picking.take() else {
            return;
        };
        let angle = slot.lock().ok().and_then(|mut place| place.take());
        let ccs = self.reading().ccs;
        if let (Some(angle), Some(draft)) = (angle, self.command_dialogs.units.as_mut()) {
            // Angle 0 counts in the drawing's coordinate system.
            draft.base_angle = ccs.angle_from_world(angle).rem_euclid(TAU);
            self.command_dialogs.units_direction.custom = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_4;

    use loricad_core::Point;

    use super::*;

    fn state() -> AppState {
        let mut state = AppState::new();
        state.command_dialogs.units = Some(state.units());
        state.command_dialogs.units_direction = Direction::of(0.0);
        state
    }

    fn base_angle(state: &AppState) -> f64 {
        state.command_dialogs.units.as_ref().unwrap().base_angle
    }

    #[test]
    fn an_axis_is_lit_and_any_other_angle_is_custom() {
        assert!(!Direction::of(0.0).custom);
        assert!(!Direction::of(3.0 * FRAC_PI_2).custom);
        assert!(!Direction::of(-FRAC_PI_2).custom, "Y-");
        assert!(Direction::of(FRAC_PI_4).custom);
        assert_eq!(axis(TAU - 1e-12), Some(0));
    }

    #[test]
    fn the_dialog_steps_aside_and_comes_back_with_the_direction() {
        let mut state = state();
        state.units_dialog_pick_direction();
        assert!(state.command_running());
        assert!(!state.modal_open(), "the canvas takes the picks");
        state.settle_command();
        state.answer_point(Point::new(10.0, 10.0));
        state.settle_command();
        state.answer_point(Point::new(20.0, 20.0));
        state.settle_command();
        assert!(state.command_dialogs.units_direction.picking.is_none());
        assert!(state.command_dialogs.units_direction.custom);
        assert!((base_angle(&state) - FRAC_PI_4).abs() < 1e-12);
        assert!(state.modal_open());
        assert_eq!(state.units().base_angle, 0.0, "nothing changes before OK");
    }

    #[test]
    fn a_direction_down_and_left_is_kept_positive() {
        let mut state = state();
        state.units_dialog_pick_direction();
        state.settle_command();
        state.answer_point(Point::new(0.0, 0.0));
        state.settle_command();
        state.answer_point(Point::new(-5.0, -5.0));
        state.settle_command();
        assert!((base_angle(&state) - 5.0 * FRAC_PI_4).abs() < 1e-12);
    }

    #[test]
    fn the_same_point_twice_is_asked_for_again() {
        let mut state = state();
        state.units_dialog_pick_direction();
        state.settle_command();
        state.answer_point(Point::new(3.0, 4.0));
        state.settle_command();
        state.answer_point(Point::new(3.0, 4.0));
        state.settle_command();
        assert!(state.command_running(), "asked for the first point again");
        state.cancel_command();
    }

    #[test]
    fn escape_brings_the_dialog_back_unchanged() {
        let mut state = state();
        state.units_dialog_pick_direction();
        state.settle_command();
        state.answer_point(Point::new(1.0, 2.0));
        state.settle_command();
        state.cancel_command();
        state.take_direction_pick();
        assert!(state.command_dialogs.units_direction.picking.is_none());
        assert!(!state.command_dialogs.units_direction.custom);
        assert_eq!(base_angle(&state), 0.0);
        assert!(state.modal_open());
    }
}
