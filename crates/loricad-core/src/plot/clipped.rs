//! What a non-rectangular viewport plots, cut to its outline.
//!
//! The viewport is first plotted through the box of its outline, then each
//! line is cut at the outline and each filled shape is cut to it. A fill is
//! cut piece by piece of the outline (the outline itself when it is convex,
//! else triangles), the pieces staying in one fill so no seam shows between
//! them. Pictures stay cut to the box.

use super::{PlotFill, PlotPath, PlotSheet};
use crate::layout::clip::{bounds_of, signed_area};
use crate::xref_clip::cut_path;
use crate::{Bounds, Point};

/// Append one viewport's plot `part` to `sheet`, cut to `outline` (a simple
/// polygon on the sheet).
pub(super) fn append_cut(sheet: &mut PlotSheet, part: PlotSheet, outline: &[Point]) {
    let pieces: Vec<(Vec<Point>, Bounds)> = convex_pieces(outline)
        .into_iter()
        .filter_map(|piece| bounds_of(&piece).map(|b| (piece, b)))
        .collect();
    let mut fills = part.fills.into_iter().peekable();
    for (i, path) in part.paths.into_iter().enumerate() {
        while let Some(fill) = fills.next_if(|f| f.after <= i) {
            push_cut_fill(sheet, fill, &pieces);
        }
        for (points, closed) in cut_path(&path.points, path.closed, outline) {
            sheet.paths.push(PlotPath {
                points,
                closed,
                rgb: path.rgb,
                width: path.width,
            });
        }
    }
    for fill in fills {
        push_cut_fill(sheet, fill, &pieces);
    }
    sheet.pictures.extend(part.pictures);
    for note in part.notes {
        if !sheet.notes.contains(&note) {
            sheet.notes.push(note);
        }
    }
}

fn push_cut_fill(sheet: &mut PlotSheet, fill: PlotFill, pieces: &[(Vec<Point>, Bounds)]) {
    let mut contours = Vec::new();
    for contour in &fill.contours {
        let Some(own) = bounds_of(contour) else {
            continue;
        };
        for (piece, bounds) in pieces {
            if !own.intersects(bounds) {
                continue;
            }
            let cut = clip_convex(contour, piece);
            if cut.len() >= 3 {
                contours.push(cut);
            }
        }
    }
    if !contours.is_empty() {
        sheet.push_text_fill(contours, fill.rgb, fill.paper);
    }
}

/// The outline as convex pieces turning counter-clockwise: itself when it is
/// convex, else triangles (ear clipping). Nothing when it cannot be cut up.
pub(crate) fn convex_pieces(outline: &[Point]) -> Vec<Vec<Point>> {
    let mut ring = outline.to_vec();
    if signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    let n = ring.len();
    let convex = (0..n).all(|i| turn(ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]) >= 0.0);
    if convex {
        return vec![ring];
    }
    triangles(&ring)
        .unwrap_or_default()
        .into_iter()
        .map(|t| t.to_vec())
        .collect()
}

/// Twice the signed area of the triangle `a b c` (positive when it turns left).
fn turn(a: Point, b: Point, c: Point) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Triangles covering a simple counter-clockwise polygon, by ear clipping.
fn triangles(ring: &[Point]) -> Option<Vec<[Point; 3]>> {
    let mut left: Vec<Point> = ring.to_vec();
    let mut out = Vec::with_capacity(ring.len());
    let size = bounds_of(ring).map_or(1.0, |b| (b.max.x - b.min.x).hypot(b.max.y - b.min.y));
    let flat = 1e-12 * size * size;
    let mut k = 0;
    let mut tried = 0;
    while left.len() > 3 {
        let m = left.len();
        k %= m;
        let (a, b, c) = (left[(k + m - 1) % m], left[k], left[(k + 1) % m]);
        let t = turn(a, b, c);
        if t.abs() <= flat {
            // A corner on a straight run: dropping it changes nothing.
            left.remove(k);
            tried = 0;
            continue;
        }
        let ear = t > 0.0
            && !left.iter().enumerate().any(|(j, &q)| {
                j != k
                    && j != (k + m - 1) % m
                    && j != (k + 1) % m
                    && turn(a, b, q) >= 0.0
                    && turn(b, c, q) >= 0.0
                    && turn(c, a, q) >= 0.0
            });
        if ear {
            out.push([a, b, c]);
            left.remove(k);
            tried = 0;
        } else {
            k += 1;
            tried += 1;
            if tried > m {
                return None;
            }
        }
    }
    if left.len() == 3 && turn(left[0], left[1], left[2]).abs() > flat {
        out.push([left[0], left[1], left[2]]);
    }
    Some(out)
}

/// The part of a polygon inside the convex counter-clockwise `piece`
/// (Sutherland-Hodgman). The polygon keeps its turning direction.
fn clip_convex(points: &[Point], piece: &[Point]) -> Vec<Point> {
    let mut ring = points.to_vec();
    let n = piece.len();
    for i in 0..n {
        if ring.is_empty() {
            break;
        }
        let (p, q) = (piece[i], piece[(i + 1) % n]);
        let side = |x: Point| turn(p, q, x);
        let mut next = Vec::with_capacity(ring.len() + 2);
        for (j, &current) in ring.iter().enumerate() {
            let previous = ring[(j + ring.len() - 1) % ring.len()];
            let (sc, sp) = (side(current), side(previous));
            if sc >= 0.0 {
                if sp < 0.0 {
                    next.push(cross_at(previous, current, sp, sc));
                }
                next.push(current);
            } else if sp >= 0.0 {
                next.push(cross_at(previous, current, sp, sc));
            }
        }
        ring = next;
    }
    ring
}

/// Where `a`-`b` crosses the line their sides `sa` and `sb` are measured from.
fn cross_at(a: Point, b: Point, sa: f64, sb: f64) -> Point {
    let t = sa / (sa - sb);
    Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn ell() -> Vec<Point> {
        vec![
            p(0.0, 0.0),
            p(100.0, 0.0),
            p(100.0, 50.0),
            p(50.0, 50.0),
            p(50.0, 100.0),
            p(0.0, 100.0),
        ]
    }

    fn area(pieces: &[Vec<Point>]) -> f64 {
        pieces.iter().map(|c| signed_area(c) / 2.0).sum()
    }

    #[test]
    fn a_convex_outline_is_one_piece_and_a_concave_one_is_cut_into_triangles() {
        let square = vec![p(0.0, 0.0), p(0.0, 10.0), p(10.0, 10.0), p(10.0, 0.0)];
        let one = convex_pieces(&square);
        assert_eq!(one.len(), 1);
        assert!(
            (area(&one) - 100.0).abs() < 1e-9,
            "turned counter-clockwise"
        );
        let pieces = convex_pieces(&ell());
        assert_eq!(pieces.len(), 4);
        assert!((area(&pieces) - 7500.0).abs() < 1e-6);
    }

    fn sheet() -> PlotSheet {
        PlotSheet {
            pictures: Vec::new(),
            folder: None,
            width: 200.0,
            height: 200.0,
            paths: Vec::new(),
            fills: Vec::new(),
            notes: Vec::new(),
        }
    }

    #[test]
    fn lines_and_fills_are_cut_to_the_outline() {
        let mut part = sheet();
        // A line across the notch of the L, and a fill over all of it.
        part.paths.push(PlotPath {
            points: vec![p(-10.0, 75.0), p(110.0, 75.0)],
            closed: false,
            rgb: [1, 2, 3],
            width: 0.5,
        });
        part.push_fill(
            vec![vec![
                p(-10.0, -10.0),
                p(110.0, -10.0),
                p(110.0, 110.0),
                p(-10.0, 110.0),
            ]],
            [4, 5, 6],
        );
        let mut out = sheet();
        append_cut(&mut out, part, &ell());
        assert_eq!(out.paths.len(), 1);
        let run = &out.paths[0].points;
        assert_eq!(run.len(), 2);
        let near = |a: Point, b: Point| (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9;
        assert!(
            near(run[0], p(0.0, 75.0)) && near(run[1], p(50.0, 75.0)),
            "{run:?}"
        );
        assert_eq!(out.paths[0].rgb, [1, 2, 3]);
        assert_eq!(out.fills.len(), 1);
        assert_eq!(out.fills[0].after, 1);
        let filled: f64 = out.fills[0]
            .contours
            .iter()
            .map(|c| signed_area(c) / 2.0)
            .sum();
        assert!((filled - 7500.0).abs() < 1e-6, "{filled}");
    }

    #[test]
    fn a_closed_path_inside_stays_whole() {
        let mut part = sheet();
        let square = vec![p(10.0, 10.0), p(20.0, 10.0), p(20.0, 20.0), p(10.0, 20.0)];
        part.paths.push(PlotPath {
            points: square.clone(),
            closed: true,
            rgb: [0, 0, 0],
            width: 0.0,
        });
        let mut out = sheet();
        append_cut(&mut out, part, &ell());
        assert_eq!(out.paths.len(), 1);
        assert!(out.paths[0].closed);
        assert_eq!(out.paths[0].points, square);
    }
}
