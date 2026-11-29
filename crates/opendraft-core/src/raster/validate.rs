//! Validation of an image's placement and clip boundary, and the clip
//! geometry that the validation and the picking tests share.

use crate::{Bounds, Point};

use super::image::{
    mag, ImageClipBoundary, ImageEntity, RasterImageError, CLIP_PIXEL_BOUND, COORD_BOUND,
    MAX_CLIP_VERTICES, MAX_PIXEL_SIDE, MIN_VECTOR,
};

impl ImageEntity {
    /// Whether this image could exist, per the limits in `image`.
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
        if self.ops.len() > super::MAX_PIXEL_OPS {
            return Err(RasterImageError::BadOps("there are too many steps"));
        }
        for op in &self.ops {
            op.validate()?;
        }
        Ok(())
    }
}

/// Whether a clip boundary could exist: a non-degenerate rectangle, or a
/// simple polygon of 3 to [`MAX_CLIP_VERTICES`] vertices.
pub(super) fn validate_boundary(boundary: &ImageClipBoundary) -> Result<(), RasterImageError> {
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

/// Whether a point is inside a rectangle given by two opposite corners
/// (order-independent), its edges included.
pub(super) fn point_in_rect(p: Point, first: Point, second: Point) -> bool {
    let min_x = first.x.min(second.x);
    let max_x = first.x.max(second.x);
    let min_y = first.y.min(second.y);
    let max_y = first.y.max(second.y);
    p.x >= min_x && p.x <= max_x && p.y >= min_y && p.y <= max_y
}

/// Whether a point is inside a closed polygon (even-odd rule); a point on an
/// edge counts as inside.
pub(super) fn point_in_polygon(p: Point, points: &[Point]) -> bool {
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

pub(super) fn distance_to_segment(p: Point, a: Point, b: Point) -> f64 {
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

/// The box the two share; a point at `a`'s corner when they do not meet, so
/// the result is never inverted.
pub(super) fn intersect_bounds(a: Bounds, b: Bounds) -> Bounds {
    let min = Point::new(a.min.x.max(b.min.x), a.min.y.max(b.min.y));
    let max = Point::new(a.max.x.min(b.max.x), a.max.y.min(b.max.y));
    if min.x > max.x || min.y > max.y {
        return Bounds::from_points(a.min, a.min);
    }
    Bounds { min, max }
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
