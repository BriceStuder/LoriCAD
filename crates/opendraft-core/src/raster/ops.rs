//! The clean-up a picture is shown after: a list of pixel operations kept on
//! the image, applied in order to the file's pixels each time it is read.
//! The file is never changed, so each can be taken off again.

use std::hash::{Hash, Hasher};

use crate::Point;

use super::image::{RasterImageError, CLIP_PIXEL_BOUND, MAX_CLIP_VERTICES};

/// The most operations one image may carry.
pub const MAX_PIXEL_OPS: usize = 64;
/// The largest speck `Despeckle` may be asked to remove, in pixels.
pub const MAX_SPECK: u32 = 10_000;

/// One step of clean-up. None changes the picture's size, so the picture
/// stays where it is on the drawing.
#[derive(Clone, Debug, PartialEq)]
pub enum PixelOp {
    /// Colours become greys.
    Grey,
    /// Light becomes dark and dark light.
    Invert,
    /// Black and white: lighter than the level (0 to 255) is white.
    Threshold(u8),
    /// Specks of dark pixels this many pixels or fewer are removed.
    Despeckle(u32),
    /// A 3 x 3 median: single-pixel noise goes, edges stay.
    Smooth,
    /// The ground colour is painted over the inside of the polygon (the
    /// outside when `outside`). The polygon is in the picture's pixels, up
    /// from the lower left corner.
    Erase { polygon: Vec<Point>, outside: bool },
}

impl PixelOp {
    /// Why this step could not exist.
    pub fn validate(&self) -> Result<(), RasterImageError> {
        match self {
            PixelOp::Despeckle(n) if *n == 0 || *n > MAX_SPECK => {
                Err(RasterImageError::BadOps("a speck size is out of range"))
            }
            PixelOp::Erase { polygon, .. } => {
                if polygon.len() < 3 || polygon.len() > MAX_CLIP_VERTICES {
                    return Err(RasterImageError::BadOps(
                        "an erase area needs three or more corners",
                    ));
                }
                let ok = |p: &Point| {
                    p.x.is_finite()
                        && p.y.is_finite()
                        && p.x.abs() <= CLIP_PIXEL_BOUND
                        && p.y.abs() <= CLIP_PIXEL_BOUND
                };
                if polygon.iter().all(ok) {
                    Ok(())
                } else {
                    Err(RasterImageError::BadOps("an erase corner is out of range"))
                }
            }
            _ => Ok(()),
        }
    }

    /// A short name for messages, in English.
    pub fn name(&self) -> &'static str {
        match self {
            PixelOp::Grey => "Grey",
            PixelOp::Invert => "Invert",
            PixelOp::Threshold(_) => "Threshold",
            PixelOp::Despeckle(_) => "Despeckle",
            PixelOp::Smooth => "Smooth",
            PixelOp::Erase { .. } => "Erase",
        }
    }
}

impl Hash for PixelOp {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            PixelOp::Threshold(n) => n.hash(state),
            PixelOp::Despeckle(n) => n.hash(state),
            PixelOp::Erase { polygon, outside } => {
                outside.hash(state);
                for p in polygon {
                    p.x.to_bits().hash(state);
                    p.y.to_bits().hash(state);
                }
            }
            PixelOp::Grey | PixelOp::Invert | PixelOp::Smooth => {}
        }
    }
}

/// A number that names a list of steps: the same list always gives the same
/// number, and the empty list gives 0.
pub fn ops_key(ops: &[PixelOp]) -> u64 {
    if ops.is_empty() {
        return 0;
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    ops.hash(&mut hasher);
    // Never 0, which means no steps.
    hasher.finish() | 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_checked_and_named() {
        assert_eq!(PixelOp::Threshold(0).validate(), Ok(()));
        assert!(PixelOp::Despeckle(0).validate().is_err());
        assert!(PixelOp::Despeckle(MAX_SPECK + 1).validate().is_err());
        let square = vec![
            Point::new(0.0, 0.0),
            Point::new(4.0, 0.0),
            Point::new(4.0, 4.0),
        ];
        assert_eq!(
            PixelOp::Erase {
                polygon: square.clone(),
                outside: false
            }
            .validate(),
            Ok(())
        );
        assert!(PixelOp::Erase {
            polygon: vec![Point::new(0.0, 0.0)],
            outside: false
        }
        .validate()
        .is_err());
        let mut far = square;
        far[1] = Point::new(f64::NAN, 0.0);
        assert!(PixelOp::Erase {
            polygon: far,
            outside: true
        }
        .validate()
        .is_err());
        assert_eq!(PixelOp::Smooth.name(), "Smooth");
    }

    #[test]
    fn the_key_is_zero_only_for_no_steps_and_follows_the_steps() {
        assert_eq!(ops_key(&[]), 0);
        let a = ops_key(&[PixelOp::Invert]);
        assert_ne!(a, 0);
        assert_eq!(a, ops_key(&[PixelOp::Invert]));
        assert_ne!(a, ops_key(&[PixelOp::Grey]));
        assert_ne!(
            ops_key(&[PixelOp::Despeckle(3)]),
            ops_key(&[PixelOp::Despeckle(4)])
        );
        assert_ne!(
            ops_key(&[PixelOp::Invert, PixelOp::Grey]),
            ops_key(&[PixelOp::Grey, PixelOp::Invert])
        );
    }
}
