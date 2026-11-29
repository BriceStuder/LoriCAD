//! The drawable image entity: its placement, clip and display settings.
//!
//! Placement is an affine map from image pixel coordinates to drawing
//! coordinates: `world = insertion + u * pixel_x + v * pixel_y`, where `u` is
//! the world displacement of one pixel along the visual bottom and `v` of one
//! pixel along the visual left side. Storing the two vectors directly (rather
//! than a centre, width, height and angle) makes rotate, mirror, scale and the
//! DXF round-trip exact, with no derived angle to reconcile against a
//! non-square or mirrored pixel.

use std::fmt;

use crate::{Bounds, Point};

use super::def::RasterImageDefId;
use super::validate::{distance_to_segment, intersect_bounds, point_in_polygon, point_in_rect};

/// The largest native pixel side an image may declare.
pub(super) const MAX_PIXEL_SIDE: u32 = 1_000_000;
/// The repository's geometry bound for a coordinate.
pub(super) const COORD_BOUND: f64 = 1e12;
/// Below this length a placement vector is treated as degenerate.
pub(super) const MIN_VECTOR: f64 = 1e-12;
/// The most vertices a clip polygon may hold.
pub(super) const MAX_CLIP_VERTICES: usize = 4_096;
/// Brightness and contrast that leave a picture as it is.
pub const NEUTRAL_LEVEL: u8 = 50;
/// The range of a clip vertex, in image pixels.
pub(super) const CLIP_PIXEL_BOUND: f64 = 1e6;

/// A drawable, selectable placement of a raster image.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageEntity {
    pub def: RasterImageDefId,
    pub insertion: Point,
    /// World displacement of one pixel along the visual bottom.
    pub u: Point,
    /// World displacement of one pixel along the visual left side.
    pub v: Point,
    pub size_px: (u32, u32),
    pub show: bool,
    pub show_when_not_aligned: bool,
    /// Background-pixel transparency, not object transparency.
    pub transparency: bool,
    /// 0–100; the defaults are 50, 50, 0.
    pub brightness: u8,
    pub contrast: u8,
    pub fade: u8,
    /// Clipping is a separate switch from the boundary: a boundary can be
    /// kept while clipping is off.
    pub clipping: bool,
    pub clip: Option<ImageClip>,
    /// Clean-up applied to the file's pixels, in order (`IMAGECLEAN`).
    pub ops: Vec<super::PixelOp>,
}

/// A clip boundary and how it is applied.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageClip {
    pub boundary: ImageClipBoundary,
    /// False = Outside mode (the default): the picture outside the boundary
    /// is hidden. True = Inside mode (`Invert clip`): the picture inside the
    /// boundary is hidden.
    pub inside: bool,
}

/// A closed boundary in image pixel coordinates.
#[derive(Clone, Debug, PartialEq)]
pub enum ImageClipBoundary {
    /// Two opposite corners in pixel coordinates; order is preserved.
    Rectangle { first: Point, second: Point },
    /// At least three vertices, in pixel coordinates, closed implicitly.
    Polygon(Vec<Point>),
}

/// Why an image entity could not exist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RasterImageError {
    ZeroOrHugePixelSize,
    BadVector(&'static str),
    BadAdjustment(&'static str),
    BadClip(&'static str),
    BadOps(&'static str),
    SingularPlacement,
}

impl fmt::Display for RasterImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RasterImageError::ZeroOrHugePixelSize => {
                f.write_str("the image has no usable pixel size")
            }
            RasterImageError::BadVector(why) => {
                write!(f, "the image placement is not usable: {why}")
            }
            RasterImageError::BadAdjustment(why) => {
                write!(f, "the image adjustment is not usable: {why}")
            }
            RasterImageError::BadClip(why) => write!(f, "the image clip is not usable: {why}"),
            RasterImageError::BadOps(why) => write!(f, "the image clean-up is not usable: {why}"),
            RasterImageError::SingularPlacement => {
                f.write_str("the image placement cannot be inverted")
            }
        }
    }
}

impl std::error::Error for RasterImageError {}

impl ImageEntity {
    /// A new image with the default display settings (shown, unclipped, 50/50/0
    /// adjustment). Returns an error for a placement that could not exist.
    pub fn new(
        def: RasterImageDefId,
        insertion: Point,
        u: Point,
        v: Point,
        size_px: (u32, u32),
    ) -> Result<Self, RasterImageError> {
        let entity = ImageEntity {
            def,
            insertion,
            u,
            v,
            size_px,
            show: true,
            show_when_not_aligned: false,
            transparency: false,
            brightness: NEUTRAL_LEVEL,
            contrast: NEUTRAL_LEVEL,
            fade: 0,
            clipping: false,
            clip: None,
            ops: Vec::new(),
        };
        entity.validate()?;
        Ok(entity)
    }

    /// A pixel position as a world position: the exact affine map.
    pub fn world_from_pixel(&self, p: Point) -> Point {
        Point::new(
            self.insertion.x + self.u.x * p.x + self.v.x * p.y,
            self.insertion.y + self.u.y * p.x + self.v.y * p.y,
        )
    }

    /// A world position as a pixel position; `None` when the placement is
    /// singular (it cannot be inverted).
    pub fn pixel_from_world(&self, p: Point) -> Option<Point> {
        let det = self.u.x * self.v.y - self.u.y * self.v.x;
        if det.abs() <= MIN_VECTOR * mag(self.u) * mag(self.v) {
            return None;
        }
        let dx = p.x - self.insertion.x;
        let dy = p.y - self.insertion.y;
        Some(Point::new(
            (dx * self.v.y - dy * self.v.x) / det,
            (self.u.x * dy - self.u.y * dx) / det,
        ))
    }

    /// The four full-image corners, in the image's local order: insertion, the
    /// far end of the bottom, the far corner, the far end of the left side.
    pub fn corners(&self) -> [Point; 4] {
        let w = self.size_px.0 as f64;
        let h = self.size_px.1 as f64;
        let origin = self.insertion;
        let bottom = Point::new(origin.x + self.u.x * w, origin.y + self.u.y * w);
        let far = Point::new(bottom.x + self.v.x * h, bottom.y + self.v.y * h);
        let left = Point::new(origin.x + self.v.x * h, origin.y + self.v.y * h);
        [origin, bottom, far, left]
    }

    /// The clip boundary vertices in pixel coordinates; a rectangle is expanded
    /// to its four corners. `None` when there is no boundary.
    pub fn clip_points(&self) -> Option<Vec<Point>> {
        let clip = self.clip.as_ref()?;
        Some(match &clip.boundary {
            ImageClipBoundary::Rectangle { first, second } => vec![
                *first,
                Point::new(second.x, first.y),
                *second,
                Point::new(first.x, second.y),
            ],
            ImageClipBoundary::Polygon(points) => points.clone(),
        })
    }

    /// The frame as world points: the clip polygon when clipping keeps what
    /// is inside it, otherwise the full image rectangle (Inside mode hides
    /// the boundary's inside, so the picture's own edge stays its frame).
    pub fn outline(&self) -> Vec<Point> {
        let keeps_inside = self.clipping && self.clip.as_ref().is_some_and(|clip| !clip.inside);
        if keeps_inside {
            if let Some(points) = self.clip_points() {
                return points.iter().map(|p| self.world_from_pixel(*p)).collect();
            }
        }
        self.corners().to_vec()
    }

    /// The box around the entity for culling and extents.
    pub fn bounds(&self) -> Bounds {
        // All four corners: a turned picture is not spanned by two of them.
        let corners = self.corners();
        let image_box = corners[1..]
            .iter()
            .fold(Bounds::from_points(corners[0], corners[0]), |b, c| {
                b.union(Bounds::from_points(*c, *c))
            });
        match (&self.clip, self.clipping) {
            (Some(clip), true) if !clip.inside => {
                let clip_box = self.clip_world_bounds();
                intersect_bounds(image_box, clip_box)
            }
            _ => image_box,
        }
    }

    /// The box around the clip boundary mapped to world; an empty boundary
    /// yields an empty box at the origin.
    fn clip_world_bounds(&self) -> Bounds {
        let Some(points) = self.clip_points() else {
            return Bounds::from_points(Point::default(), Point::default());
        };
        let world: Vec<Point> = points.iter().map(|p| self.world_from_pixel(*p)).collect();
        let mut bounds = Bounds::from_points(world[0], world[0]);
        for p in &world[1..] {
            bounds = bounds.union(Bounds::from_points(*p, *p));
        }
        bounds
    }

    /// Whether a world point lies on the visible part of the image: inside
    /// the picture, and kept by the clip when one is on.
    pub fn contains(&self, world: Point) -> bool {
        let Some(px) = self.pixel_from_world(world) else {
            return false;
        };
        let (w, h) = (self.size_px.0 as f64, self.size_px.1 as f64);
        if px.x < 0.0 || px.x > w || px.y < 0.0 || px.y > h {
            return false;
        }
        if self.clipping {
            if let Some(clip) = &self.clip {
                let in_clip = match &clip.boundary {
                    ImageClipBoundary::Rectangle { first, second } => {
                        point_in_rect(px, *first, *second)
                    }
                    ImageClipBoundary::Polygon(points) => point_in_polygon(px, points),
                };
                // Outside mode hides what is outside the boundary.
                return if clip.inside { !in_clip } else { in_clip };
            }
        }
        true
    }

    /// The distance from a world point to the visible boundary, for picking.
    pub fn distance_to_boundary(&self, world: Point) -> f64 {
        let outline = self.outline();
        let n = outline.len();
        if n == 0 {
            return f64::INFINITY;
        }
        let mut best = f64::INFINITY;
        for i in 0..n {
            let a = outline[i];
            let b = outline[(i + 1) % n];
            best = best.min(distance_to_segment(world, a, b));
        }
        best
    }

    /// The image width in drawing units.
    pub fn width_units(&self) -> f64 {
        mag(self.u) * self.size_px.0 as f64
    }

    /// The image height in drawing units.
    pub fn height_units(&self) -> f64 {
        mag(self.v) * self.size_px.1 as f64
    }

    /// The image's angle: the direction of its U-vector.
    pub fn angle(&self) -> f64 {
        self.u.y.atan2(self.u.x)
    }

    /// The image shifted by `(dx, dy)`; the clip stays on its pixels.
    pub fn translated(&self, dx: f64, dy: f64) -> Self {
        ImageEntity {
            insertion: self.insertion.translated(dx, dy),
            ..self.clone()
        }
    }

    /// The image turned about `center`; both vectors rotate exactly.
    pub fn rotated(&self, center: Point, angle: f64) -> Self {
        let turn = |p: Point| p.rotated(Point::default(), angle);
        ImageEntity {
            insertion: self.insertion.rotated(center, angle),
            u: turn(self.u),
            v: turn(self.v),
            ..self.clone()
        }
    }

    /// The image reflected in the line through `a` and `b`; the picture
    /// mirrors (the determinant changes sign) and the clip follows the pixels.
    pub fn mirrored(&self, a: Point, b: Point) -> Self {
        ImageEntity {
            insertion: self.insertion.mirrored(a, b),
            u: mirror_vector(self.u, a, b),
            v: mirror_vector(self.v, a, b),
            ..self.clone()
        }
    }

    /// The image enlarged by `factor` about `base`; both vectors scale.
    pub fn scaled(&self, base: Point, factor: f64) -> Self {
        ImageEntity {
            insertion: self.insertion.scaled(base, factor),
            u: Point::new(self.u.x * factor, self.u.y * factor),
            v: Point::new(self.v.x * factor, self.v.y * factor),
            ..self.clone()
        }
    }

    /// The image with corner grip `index` (0..4 in [`corners`](Self::corners)
    /// order) dragged to `to`, the opposite corner staying fixed. The pixel
    /// count is unchanged; the per-pixel vectors scale so the corner lands on
    /// `to`. Dragging past the opposite corner mirrors the image. `None` when
    /// the result would be degenerate.
    pub fn with_grip_moved(&self, index: usize, to: Point) -> Option<Self> {
        if index > 3 || !to.x.is_finite() || !to.y.is_finite() {
            return None;
        }
        let corners = self.corners();
        let anchor = corners[(index + 2) % 4];
        let (w, h) = (self.size_px.0 as f64, self.size_px.1 as f64);
        let det = self.u.x * self.v.y - self.u.y * self.v.x;
        if det.abs() <= MIN_VECTOR * mag(self.u) * mag(self.v) {
            return None;
        }
        let dx = to.x - anchor.x;
        let dy = to.y - anchor.y;
        let a = (dx * self.v.y - dy * self.v.x) / det;
        let b = (self.u.x * dy - self.u.y * dx) / det;
        let (wp, hp) = match index {
            0 => (-a, -b),
            1 => (a, -b),
            2 => (a, b),
            3 => (-a, b),
            _ => return None,
        };
        if wp <= w * 1e-9 || hp <= h * 1e-9 {
            return None;
        }
        let u = Point::new(self.u.x * (wp / w), self.u.y * (wp / w));
        let v = Point::new(self.v.x * (hp / h), self.v.y * (hp / h));
        // The anchor's local coordinates in pixel units.
        let (ax, ay) = match index {
            0 => (w, h),
            1 => (0.0, h),
            2 => (0.0, 0.0),
            3 => (w, 0.0),
            _ => return None,
        };
        let insertion = Point::new(
            anchor.x - (ax * u.x + ay * v.x),
            anchor.y - (ax * u.y + ay * v.y),
        );
        Some(ImageEntity {
            insertion,
            u,
            v,
            ..self.clone()
        })
    }
}

/// A direction reflected in the line through the origin parallel to `a`–`b`.
/// Unlike [`Point::mirrored`], this does not translate the vector by the
/// line's offset.
fn mirror_vector(p: Point, a: Point, b: Point) -> Point {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len_sq = dx * dx + dy * dy;
    if len_sq == 0.0 {
        return p;
    }
    let t = (p.x * dx + p.y * dy) / len_sq;
    let foot = Point::new(t * dx, t * dy);
    Point::new(2.0 * foot.x - p.x, 2.0 * foot.y - p.y)
}

pub(super) fn mag(p: Point) -> f64 {
    (p.x * p.x + p.y * p.y).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(size: (u32, u32)) -> ImageEntity {
        ImageEntity::new(
            RasterImageDefId(1),
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(0.0, 1.0),
            size,
        )
        .unwrap()
    }

    #[test]
    fn the_affine_map_round_trips() {
        let image = image((10, 20));
        for p in [
            Point::new(0.0, 0.0),
            Point::new(5.0, 7.0),
            Point::new(10.0, 20.0),
        ] {
            let back = image.pixel_from_world(image.world_from_pixel(p)).unwrap();
            assert!((back.x - p.x).abs() < 1e-9 && (back.y - p.y).abs() < 1e-9);
        }
    }

    #[test]
    fn corners_span_the_full_image() {
        let image = image((10, 20));
        let corners = image.corners();
        assert_eq!(corners[0], Point::new(0.0, 0.0));
        assert_eq!(corners[1], Point::new(10.0, 0.0));
        assert_eq!(corners[2], Point::new(10.0, 20.0));
        assert_eq!(corners[3], Point::new(0.0, 20.0));
        assert_eq!(image.bounds().max, Point::new(10.0, 20.0));
    }

    #[test]
    fn a_rotated_image_bounds_its_turned_corners() {
        let image = image((10, 10)).rotated(Point::new(0.0, 0.0), std::f64::consts::FRAC_PI_2);
        let b = image.bounds();
        assert!((b.min.x + 10.0).abs() < 1e-9 && (b.max.y - 10.0).abs() < 1e-9);
        assert!(b.max.x.abs() < 1e-9 && b.min.y.abs() < 1e-9);
    }

    #[test]
    fn contains_uses_the_clip_when_present() {
        let mut image = image((10, 10));
        image.clip = Some(ImageClip {
            boundary: ImageClipBoundary::Rectangle {
                first: Point::new(2.0, 2.0),
                second: Point::new(8.0, 8.0),
            },
            inside: false,
        });
        image.clipping = true;
        // Outside mode, the default: what is inside the boundary stays.
        assert!(image.contains(Point::new(5.0, 5.0)));
        assert!(!image.contains(Point::new(1.0, 1.0)));
        // Inverted: what is inside the boundary goes.
        image.clip.as_mut().unwrap().inside = true;
        assert!(!image.contains(Point::new(5.0, 5.0)));
        assert!(image.contains(Point::new(1.0, 1.0)));
        // Off: the whole picture, whatever the boundary.
        image.clipping = false;
        assert!(image.contains(Point::new(5.0, 5.0)) && image.contains(Point::new(1.0, 1.0)));
        // Never beyond the picture.
        assert!(!image.contains(Point::new(11.0, 5.0)));
    }

    #[test]
    fn the_frame_is_the_boundary_in_outside_mode_and_the_picture_in_inside_mode() {
        let mut image = image((10, 10));
        image.clip = Some(ImageClip {
            boundary: ImageClipBoundary::Rectangle {
                first: Point::new(2.0, 2.0),
                second: Point::new(8.0, 8.0),
            },
            inside: false,
        });
        image.clipping = true;
        assert_eq!(image.outline()[0], Point::new(2.0, 2.0));
        image.clip.as_mut().unwrap().inside = true;
        assert_eq!(image.outline(), image.corners().to_vec());
    }

    #[test]
    fn a_polygon_clip_keeps_what_is_inside_it() {
        let mut image = image((10, 10));
        image.clip = Some(ImageClip {
            boundary: ImageClipBoundary::Polygon(vec![
                Point::new(0.0, 0.0),
                Point::new(10.0, 0.0),
                Point::new(0.0, 10.0),
            ]),
            inside: false,
        });
        image.clipping = true;
        assert!(image.contains(Point::new(2.0, 2.0)));
        assert!(!image.contains(Point::new(8.0, 8.0)));
        assert!(image.validate().is_ok());
    }

    #[test]
    fn a_turned_image_is_bounded_by_all_its_corners() {
        let image = image((10, 10)).rotated(Point::new(0.0, 0.0), std::f64::consts::FRAC_PI_4);
        let r = 10.0 * std::f64::consts::FRAC_1_SQRT_2;
        let b = image.bounds();
        assert!((b.min.x + r).abs() < 1e-9 && (b.max.x - r).abs() < 1e-9);
        assert!(b.min.y.abs() < 1e-9 && (b.max.y - 2.0 * r).abs() < 1e-9);
    }

    #[test]
    fn a_clip_beside_the_picture_leaves_an_empty_box_not_an_inverted_one() {
        let mut image = image((10, 10));
        image.clip = Some(ImageClip {
            boundary: ImageClipBoundary::Rectangle {
                first: Point::new(20.0, 20.0),
                second: Point::new(30.0, 30.0),
            },
            inside: false,
        });
        image.clipping = true;
        let b = image.bounds();
        assert!(b.min.x <= b.max.x && b.min.y <= b.max.y);
    }

    #[test]
    fn zero_and_huge_sizes_are_refused() {
        assert!(ImageEntity::new(
            RasterImageDefId(1),
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(0.0, 1.0),
            (0, 10)
        )
        .is_err());
    }

    #[test]
    fn parallel_vectors_are_refused() {
        assert_eq!(
            ImageEntity::new(
                RasterImageDefId(1),
                Point::new(0.0, 0.0),
                Point::new(1.0, 0.0),
                Point::new(2.0, 0.0),
                (10, 10)
            ),
            Err(RasterImageError::SingularPlacement)
        );
    }

    #[test]
    fn a_self_intersecting_clip_is_refused() {
        let mut image = image((10, 10));
        image.clip = Some(ImageClip {
            boundary: ImageClipBoundary::Polygon(vec![
                Point::new(0.0, 0.0),
                Point::new(10.0, 10.0),
                Point::new(0.0, 10.0),
                Point::new(10.0, 0.0),
            ]),
            inside: false,
        });
        assert!(matches!(
            image.validate(),
            Err(RasterImageError::BadClip(_))
        ));
    }

    #[test]
    fn mirror_twice_is_identity() {
        let image = image((10, 10)).rotated(Point::new(1.0, 1.0), 0.7);
        let (a, b) = (Point::new(0.0, 0.0), Point::new(1.0, 1.0));
        let twice = image.mirrored(a, b).mirrored(a, b);
        assert!((twice.insertion.x - image.insertion.x).abs() < 1e-9);
        assert!((twice.u.x - image.u.x).abs() < 1e-9);
    }
}
