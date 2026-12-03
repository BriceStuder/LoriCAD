//! Sizes and rates the canvas view uses.

/// Minimum on-screen distance between grid lines.
pub(super) const GRID_MIN_PX: f64 = 16.0;
/// A heavier grid line every this many lines.
pub(super) const GRID_MAJOR_EVERY: i64 = 5;
/// Zoom per mouse wheel point (exponential, so it feels even at any scale).
pub(super) const WHEEL_ZOOM_RATE: f32 = 0.003;
/// Width of the translucent highlight under selected/hovered entities.
pub(super) const HIGHLIGHT_WIDTH: f32 = 6.0;
/// A drag shorter than this (screen points) is not a selection box.
pub(super) const BOX_MIN_PX: f32 = 4.0;
