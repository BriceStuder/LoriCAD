//! What the pointer is doing, for the whole app: where it is over the canvas,
//! the snap point it has, the snap override waiting for the next point, and
//! the two pop-up menus.

use loricad_canvas::SnapPoint;
use loricad_core::Point;

use crate::snap_once::OneShot;

#[derive(Default)]
pub struct PointerState {
    /// World position under the pointer on the last frame, if over the canvas.
    pub cursor: Option<Point>,
    /// The snap point in force at the pointer on the last frame.
    pub snap_now: Option<SnapPoint>,
    /// The snap override or `FRO`/`M2P` chain waiting for the next point.
    pub(crate) once: OneShot,
    /// Where the snap override menu is open (screen position), if it is.
    pub snap_menu: Option<(f32, f32)>,
    /// Where the right-click context menu is open (screen position), if it is.
    pub context_menu: Option<(f32, f32)>,
    /// The menu of a hovered array grip.
    pub(crate) array_menu: crate::array_grip_menu::ArrayMenu,
}
