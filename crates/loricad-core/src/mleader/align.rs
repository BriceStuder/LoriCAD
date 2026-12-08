//! MLEADERALIGN: moving the text of several multileaders (and the landings
//! that lead to it) onto a line, the leaders' tips staying where they are.

use super::entity::MLeader;
use crate::Point;

/// How the multileaders are spaced along the line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AlignSpacing {
    /// Each keeps its place along the line.
    Current,
    /// The first and last stay and the others are spread evenly between.
    Distribute,
    /// This far apart, in the order they are in along the line, the base one
    /// staying where it is.
    Fixed(f64),
}

impl MLeader {
    /// With the text and the landing moved by `(dx, dy)` and the leader
    /// lines' other points left, so the lines stretch or shorten.
    pub fn with_content_moved(&self, dx: f64, dy: f64) -> MLeader {
        self.moved_by(|_| false, true, dx, dy)
    }
}

/// Where each of `items` goes: the same multileaders with their content on the
/// line through the content of `items[base]` along `direction`. `None` when
/// `base` is out of range or `direction` has no length.
pub fn align_contents(
    items: &[MLeader],
    base: usize,
    direction: Point,
    spacing: AlignSpacing,
) -> Option<Vec<MLeader>> {
    let origin = items.get(base)?.landing_end();
    let length = direction.x.hypot(direction.y);
    if !(length.is_finite() && length > 1e-12) {
        return None;
    }
    let d = Point::new(direction.x / length, direction.y / length);
    let anchors: Vec<Point> = items.iter().map(MLeader::landing_end).collect();
    // How far along the line each is now.
    let along: Vec<f64> = anchors
        .iter()
        .map(|a| (a.x - origin.x) * d.x + (a.y - origin.y) * d.y)
        .collect();
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|a, b| along[*a].total_cmp(&along[*b]));
    let mut target = along.clone();
    match spacing {
        AlignSpacing::Current => {}
        AlignSpacing::Distribute if items.len() > 2 => {
            let (first, last) = (along[order[0]], along[order[items.len() - 1]]);
            let step = (last - first) / (items.len() - 1) as f64;
            for (rank, &i) in order.iter().enumerate() {
                target[i] = first + step * rank as f64;
            }
        }
        AlignSpacing::Distribute => {}
        AlignSpacing::Fixed(gap) => {
            let base_rank = order.iter().position(|&i| i == base)? as f64;
            for (rank, &i) in order.iter().enumerate() {
                target[i] = along[base] + gap * (rank as f64 - base_rank);
            }
        }
    }
    Some(
        items
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let to = Point::new(origin.x + target[i] * d.x, origin.y + target[i] * d.y);
                m.with_content_moved(to.x - anchors[i].x, to.y - anchors[i].y)
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mleader::MLeaderStyle;

    fn at(x: f64, y: f64) -> MLeader {
        MLeader::build(
            &MLeaderStyle::standard(),
            vec![Point::new(x, y), Point::new(x + 10.0, y + 10.0)],
            "N",
        )
        .unwrap()
    }

    fn ends(items: &[MLeader]) -> Vec<Point> {
        items.iter().map(MLeader::landing_end).collect()
    }

    #[test]
    fn contents_land_on_the_line_and_keep_their_places_along_it() {
        let items = [at(0.0, 0.0), at(50.0, 30.0), at(100.0, -20.0)];
        let out = align_contents(&items, 0, Point::new(1.0, 0.0), AlignSpacing::Current).unwrap();
        let y = items[0].landing_end().y;
        for (o, i) in ends(&out).iter().zip(ends(&items)) {
            assert!((o.y - y).abs() < 1e-9);
            assert!((o.x - i.x).abs() < 1e-9);
        }
        // The tips stay, so a line now runs to the moved landing.
        assert_eq!(out[1].lines[0][0], items[1].lines[0][0]);
        assert!((out[1].landing_start().unwrap().y - y).abs() < 1e-9);
        assert!(out[1].validate().is_ok());
    }

    #[test]
    fn distribute_spreads_the_middle_ones_evenly() {
        let items = [at(0.0, 0.0), at(10.0, 5.0), at(100.0, 9.0), at(60.0, 2.0)];
        let out =
            align_contents(&items, 0, Point::new(1.0, 0.0), AlignSpacing::Distribute).unwrap();
        let mut xs: Vec<f64> = ends(&out).iter().map(|p| p.x).collect();
        xs.sort_by(f64::total_cmp);
        let first = xs[0];
        for (k, x) in xs.iter().enumerate() {
            assert!((x - (first + k as f64 * (xs[3] - first) / 3.0)).abs() < 1e-9);
        }
    }

    #[test]
    fn fixed_spacing_keeps_the_base_and_the_order() {
        let items = [at(0.0, 0.0), at(30.0, 5.0), at(10.0, 9.0)];
        let out =
            align_contents(&items, 2, Point::new(1.0, 0.0), AlignSpacing::Fixed(25.0)).unwrap();
        let e = ends(&out);
        // Order along the line: 0, 2, 1; the base (2) stays.
        assert!((e[2].x - items[2].landing_end().x).abs() < 1e-9);
        assert!((e[0].x - (e[2].x - 25.0)).abs() < 1e-9);
        assert!((e[1].x - (e[2].x + 25.0)).abs() < 1e-9);
    }

    #[test]
    fn a_direction_without_length_or_a_missing_base_aligns_nothing() {
        let items = [at(0.0, 0.0)];
        assert!(align_contents(&items, 0, Point::new(0.0, 0.0), AlignSpacing::Current).is_none());
        assert!(align_contents(&items, 3, Point::new(1.0, 0.0), AlignSpacing::Current).is_none());
    }
}
