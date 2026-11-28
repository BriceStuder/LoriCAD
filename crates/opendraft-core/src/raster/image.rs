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

/// The largest native pixel side an image may declare.
const MAX_PIXEL_SIDE: u32 = 1_000_000;
/// The repository's geometry bound for a coordinate.
const COORD_BOUND: f64 = 1e12;
/// Below this length a placement vector is treated as degenerate.
const MIN_VECTOR: f64 = 1e-12;
/// The most vertices a clip polygon may hold.
const MAX_CLIP_VERTICES: usize = 4_096;
/// The range of a clip vertex, in image pixels.
const CLIP_PIXEL_BOUND: f64 = 1e6;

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
}

/// A clip boundary and how it is applied.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageClip {
    pub boundary: ImageClipBoundary,
    /// False = Outside (the default), true = Inside (`Invert clip`).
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
            brightness: 50,
            contrast: 50,
            fade: 0,
            clipping: false,
            clip: None,
        };
        entity.validate()?;
        Ok(entity)
    }

    /// Whether this image could exist, per the limits above.
    pub fn validate(&self) -> Result<(), RasterImageError> {
        let (w, h) = self.size_px;
        if w == 0 || h == 0 || w > MAX_PIXEL_SIDE || h > MAX_PIXEL_SIDE {
            return Err(RasterImageError::ZeroOrHugePixelSize);
        }
        for p in [self.insertion, self.u, self.v] {
            if !p.x.is_finite()
                || !p.y.is_finite()
                || p.x.abs() > COORD_BOUND
                || p.y.abs() > COORD_BOUND
            {
                return Err(RasterImageError::BadVector(
                    "a coordinate is not a usable number",
                ));
            }
        }
        let mag_u = mag(self.u);
        let mag_v = mag(self.v);
        if mag_u <= MIN_VECTOR || mag_v <= MIN_VECTOR {
            return Err(RasterImageError::BadVector("a pixel vector is too short"));
        }
        let cross = self.u.x * self.v.y - self.u.y * self.v.x;
        if cross.abs() <= MIN_VECTOR * mag_u * mag_v {
            return Err(RasterImageError::SingularPlacement);
        }
        if self.brightness > 100 || self.contrast > 100 || self.fade > 100 {
            return Err(RasterImageError::BadAdjustment("a value is above 100"));
        }
        if self.clipping && self.clip.is_none() {
            return Err(RasterImageError::BadClip(
                "clipping is on but there is no boundary",
            ));
        }
        if let Some(clip) = &self.clip {
            validate_boundary(&clip.boundary)?;
        }
        Ok(())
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

    /// The effective visible boundary as world points: the clip polygon when
    /// clipping is on, otherwise the full image rectangle.
    pub fn outline(&self) -> Vec<Point> {
        if self.clipping {
            if let Some(points) = self.clip_points() {
                return points.iter().map(|p| self.world_from_pixel(*p)).collect();
            }
        }
        self.corners().to_vec()
    }

    /// The box around the entity for culling and extents.
    pub fn bounds(&self) -> Bounds {
        let image_box = Bounds::from_points(self.corners()[0], self.corners()[2]);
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

    /// Whether a world point lies inside the visible part of the image.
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
                return if clip.inside { in_clip } else { !in_clip };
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

fn mag(p: Point) -> f64 {
    (p.x * p.x + p.y * p.y).sqrt()
}

fn validate_boundary(boundary: &ImageClipBoundary) -> Result<(), RasterImageError> {
    match boundary {
        ImageClipBoundary::Rectangle { first, second } => {
            let finite = [first, second]
                .iter()
                .all(|p| p.x.is_finite() && p.y.is_finite());
            if !finite
                || first.x.abs() > CLIP_PIXEL_BOUND
                || first.y.abs() > CLIP_PIXEL_BOUND
                || second.x.abs() > CLIP_PIXEL_BOUND
                || second.y.abs() > CLIP_PIXEL_BOUND
            {
                return Err(RasterImageError::BadClip("a corner is out of range"));
            }
            if (first.x - second.x).abs() < 1e-9 || (first.y - second.y).abs() < 1e-9 {
                return Err(RasterImageError::BadClip("the rectangle has no area"));
            }
            Ok(())
        }
        ImageClipBoundary::Polygon(points) => {
            if points.len() < 3 {
                return Err(RasterImageError::BadClip(
                    "a polygon needs at least three vertices",
                ));
            }
            if points.len() > MAX_CLIP_VERTICES {
                return Err(RasterImageError::BadClip(
                    "the boundary has too many vertices",
                ));
            }
            for p in points {
                if !p.x.is_finite()
                    || !p.y.is_finite()
                    || p.x.abs() > CLIP_PIXEL_BOUND
                    || p.y.abs() > CLIP_PIXEL_BOUND
                {
                    return Err(RasterImageError::BadClip("a vertex is out of range"));
                }
            }
            for i in 0..points.len() {
                if points[i] == points[(i + 1) % points.len()] {
                    return Err(RasterImageError::BadClip("a vertex repeats"));
                }
            }
            if polygon_area(points).abs() < 1e-9 {
                return Err(RasterImageError::BadClip("the boundary has no area"));
            }
            if polygon_self_intersects(points) {
                return Err(RasterImageError::BadClip("the boundary crosses itself"));
            }
            Ok(())
        }
    }
}

/// The signed area of a closed polygon (the shoelace formula).
fn polygon_area(points: &[Point]) -> f64 {
    let n = points.len();
    let mut sum = 0.0;
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        sum += a.x * b.y - b.x * a.y;
    }
    sum / 2.0
}

/// Whether any two non-adjacent segments of the closed polygon cross or touch.
fn polygon_self_intersects(points: &[Point]) -> bool {
    let n = points.len();
    for i in 0..n {
        let a1 = points[i];
        let a2 = points[(i + 1) % n];
        for j in i + 1..n {
            // Adjacent segments share a vertex and are expected to touch there.
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            let b1 = points[j];
            let b2 = points[(j + 1) % n];
            if segments_intersect(a1, a2, b1, b2) {
                return true;
            }
        }
    }
    false
}

fn orientation(a: Point, b: Point, c: Point) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn on_segment(a: Point, b: Point, c: Point) -> bool {
    c.x >= a.x.min(b.x) && c.x <= a.x.max(b.x) && c.y >= a.y.min(b.y) && c.y <= a.y.max(b.y)
}

fn segments_intersect(a: Point, b: Point, c: Point, d: Point) -> bool {
    let o1 = orientation(a, b, c);
    let o2 = orientation(a, b, d);
    let o3 = orientation(c, d, a);
    let o4 = orientation(c, d, b);
    if o1 * o2 < 0.0 && o3 * o4 < 0.0 {
        return true;
    }
    if o1 == 0.0 && on_segment(a, b, c) {
        return true;
    }
    if o2 == 0.0 && on_segment(a, b, d) {
        return true;
    }
    if o3 == 0.0 && on_segment(c, d, a) {
        return true;
    }
    if o4 == 0.0 && on_segment(c, d, b) {
        return true;
    }
    false
}

/// Whether a point is inside a rectangle given by two opposite corners
/// (order-independent), its edges included.
fn point_in_rect(p: Point, first: Point, second: Point) -> bool {
    let min_x = first.x.min(second.x);
    let max_x = first.x.max(second.x);
    let min_y = first.y.min(second.y);
    let max_y = first.y.max(second.y);
    p.x >= min_x && p.x <= max_x && p.y >= min_y && p.y <= max_y
}

/// Whether a point is inside a closed polygon (even-odd rule); a point on an
/// edge counts as inside.
fn point_in_polygon(p: Point, points: &[Point]) -> bool {
    let n = points.len();
    let mut inside = false;
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        if orientation(a, b, p) == 0.0 && on_segment(a, b, p) {
            return true;
        }
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if p.x < x {
                inside = !inside;
            }
        }
    }
    inside
}

fn distance_to_segment(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len_sq = dx * dx + dy * dy;
    if len_sq == 0.0 {
        return mag(Point::new(p.x - a.x, p.y - a.y));
    }
    let t = ((p.x - a.x) * dx + (p.y - a.y) * dy) / len_sq;
    let t = t.clamp(0.0, 1.0);
    let foot = Point::new(a.x + t * dx, a.y + t * dy);
    mag(Point::new(p.x - foot.x, p.y - foot.y))
}

fn intersect_bounds(a: Bounds, b: Bounds) -> Bounds {
    Bounds {
        min: Point::new(a.min.x.max(b.min.x), a.min.y.max(b.min.y)),
        max: Point::new(a.max.x.min(b.max.x), a.max.y.min(b.max.y)),
    }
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
        assert!(image.contains(Point::new(1.0, 1.0)));
        assert!(!image.contains(Point::new(5.0, 5.0)));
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
