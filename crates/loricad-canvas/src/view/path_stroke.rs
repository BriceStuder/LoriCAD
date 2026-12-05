//! Stroking an outline through egui without its join spikes.
//!
//! egui joins two segments of a path by averaging their sides. Where a path
//! turns back on itself that average is next to nothing, its direction is
//! rounding noise, and the corner it gives can be thrown across the screen: a
//! streak that is not in the drawing, comes and goes as the view moves (the
//! noise is in the screen positions) and cannot be picked. Paths meet it at a
//! reversal (a polyline that runs out and straight back) and at points closer
//! together than rounding can tell apart, whose direction is noise too. So
//! points on top of the one before are dropped, and a path is cut where it
//! turns back, each part stroked on its own. Sharply turning loops use
//! egui's open stroke around the full contour, which bevels the joins.

use egui::{Painter, Pos2, Shape, Stroke};

/// Points closer than this (screen points) to the one before are dropped: a
/// segment that short shows nothing, and its direction is unreliable.
const SAME_POINT: f32 = 0.05;
/// Two segments whose directions' dot product is below this turn back on
/// each other (within about a degree), and the path is cut between them.
const TURNS_BACK: f32 = -0.9998;
/// At this dot product a closed join extends four times the stroke radius:
/// the miter multiplier is 1 / sqrt((1 + dot) / 2).
const CLOSED_MITER_LIMIT: f32 = -0.875;

/// Stroke `path` (closed back to its start if `closed`), as
/// `Shape::line`/`Shape::closed_line` would, with bounded corner joins.
pub(super) fn stroke_path(painter: &Painter, path: Vec<Pos2>, closed: bool, stroke: Stroke) {
    for (part, closed) in parts(path, closed) {
        painter.add(if closed {
            Shape::closed_line(part, stroke)
        } else {
            Shape::line(part, stroke)
        });
    }
}

/// The pieces `path` is stroked as, each with whether it is closed.
fn parts(path: Vec<Pos2>, closed: bool) -> Vec<(Vec<Pos2>, bool)> {
    let mut kept: Vec<Pos2> = Vec::with_capacity(path.len());
    for p in path {
        if kept.last().is_none_or(|q| q.distance(p) >= SAME_POINT) {
            kept.push(p);
        }
    }
    if closed {
        while kept.len() > 1 && kept[0].distance(kept[kept.len() - 1]) < SAME_POINT {
            kept.pop();
        }
    }
    if kept.len() < 3 {
        return vec![(kept, false)];
    }
    let mut closing_turn = 1.0;
    if closed {
        closing_turn = turn_dot(kept[kept.len() - 1], kept[0], kept[1]);
        kept.push(kept[0]);
    }
    let mut needs_bevel = closing_turn < CLOSED_MITER_LIMIT;
    let mut cuts = Vec::new();
    for (i, p) in kept.windows(3).enumerate() {
        let dot = turn_dot(p[0], p[1], p[2]);
        needs_bevel |= dot < CLOSED_MITER_LIMIT;
        if dot < TURNS_BACK {
            cuts.push(i + 1);
        }
    }
    if closed && cuts.is_empty() && closing_turn >= TURNS_BACK {
        if !needs_bevel {
            kept.pop();
            return vec![(kept, true)];
        }
        // Close the contour through a seam on a straight segment, so egui
        // can bevel every sharp corner using its open stroke.
        let seam = kept[0].lerp(kept[1], 0.5);
        kept[0] = seam;
        kept.push(seam);
    }
    if cuts.is_empty() {
        return vec![(kept, false)];
    }
    let mut out = Vec::with_capacity(cuts.len() + 1);
    let mut from = 0;
    for at in cuts.into_iter().chain([kept.len() - 1]) {
        out.push((kept[from..=at].to_vec(), false));
        from = at;
    }
    out
}

/// The cosine of the turn from segment `ab` to `bc`.
fn turn_dot(a: Pos2, b: Pos2, c: Pos2) -> f32 {
    let (d0, d1) = ((b - a).normalized(), (c - b).normalized());
    d0.dot(d1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn a_plain_path_is_stroked_as_it_is() {
        let path = vec![pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0)];
        assert_eq!(parts(path.clone(), false), vec![(path.clone(), false)]);
        assert_eq!(parts(path.clone(), true), vec![(path, true)]);
    }

    #[test]
    fn a_path_that_turns_back_is_cut_there() {
        let path = vec![pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(3.0, 0.0)];
        assert_eq!(
            parts(path, false),
            vec![
                (vec![pos2(0.0, 0.0), pos2(10.0, 0.0)], false),
                (vec![pos2(10.0, 0.0), pos2(3.0, 0.0)], false),
            ]
        );
    }

    #[test]
    fn points_on_top_of_each_other_are_one() {
        let path = vec![
            pos2(0.0, 0.0),
            pos2(10.0, 0.0),
            pos2(10.0, 0.000_01),
            pos2(10.0, 10.0),
        ];
        let want = vec![pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0)];
        assert_eq!(parts(path, false), vec![(want, false)]);
    }

    /// The outline that showed the streak (`render_issue_1`): out along an
    /// arc, a hair across, straight back, and a hair across to the start.
    /// The hairs are dropped and the sharp corners use open joins.
    #[test]
    fn a_closed_sliver_that_runs_out_and_back_loses_its_hairs() {
        let arc = [pos2(0.0, 0.0), pos2(40.0, 60.0), pos2(100.0, 200.0)];
        let mut path = arc.to_vec();
        path.push(pos2(100.0, 200.000_02));
        path.push(pos2(0.0, 0.000_01));
        let seam = arc[0].lerp(arc[1], 0.5);
        assert_eq!(
            parts(path, true),
            vec![(vec![seam, arc[1], arc[2], arc[0], seam], false)]
        );
    }

    #[test]
    fn a_closed_path_turning_back_at_its_start_is_cut_there() {
        // Out and back along a line, closed: the start is where it turns.
        let path = vec![pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(20.0, 0.0)];
        let pieces = parts(path, true);
        assert_eq!(
            pieces,
            vec![
                (
                    vec![pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(20.0, 0.0)],
                    false
                ),
                (vec![pos2(20.0, 0.0), pos2(0.0, 0.0)], false),
            ]
        );
    }
}
