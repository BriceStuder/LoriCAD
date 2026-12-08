//! Adding a leader line to a multileader and taking one away. Every line
//! ends where the landing starts, so they all reach the same text.

use super::entity::{MLeader, MAX_LINES};
use crate::Point;

/// Why a leader line cannot be removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaderRemoval {
    /// It is the only one.
    Last,
    /// There is no such line.
    Missing,
    /// It is the line the landing leaves, and the next does not end where
    /// it does, so the landing would have nowhere to go.
    Landing,
}

fn distance_to_segment(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length2 = dx * dx + dy * dy;
    let t = if length2 == 0.0 {
        0.0
    } else {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length2).clamp(0.0, 1.0)
    };
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

impl MLeader {
    /// With one more leader line, from `arrow` to where the landing starts.
    /// `None` when `arrow` is that point or there are as many lines as one
    /// holds.
    pub fn with_leader_added(&self, arrow: Point) -> Option<MLeader> {
        let landing = self.landing_start()?;
        if self.lines.len() >= MAX_LINES || (arrow.x - landing.x).hypot(arrow.y - landing.y) < 1e-9
        {
            return None;
        }
        let mut made = self.clone();
        made.lines.push(vec![arrow, landing]);
        made.validate().ok()?;
        Some(made)
    }

    /// The leader line nearest `p`, and how far it is.
    pub fn nearest_line(&self, p: Point) -> Option<(usize, f64)> {
        self.lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                let d = line
                    .windows(2)
                    .map(|w| distance_to_segment(p, w[0], w[1]))
                    .fold(f64::INFINITY, f64::min);
                (i, d)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Without leader line `index`.
    pub fn with_leader_removed(&self, index: usize) -> Result<MLeader, LeaderRemoval> {
        if index >= self.lines.len() {
            return Err(LeaderRemoval::Missing);
        }
        if self.lines.len() == 1 {
            return Err(LeaderRemoval::Last);
        }
        let tail = |i: usize| self.lines[i].last().copied().unwrap_or_default();
        if index == 0 && (tail(0).x - tail(1).x).hypot(tail(0).y - tail(1).y) > 1e-9 {
            return Err(LeaderRemoval::Landing);
        }
        let mut made = self.clone();
        made.lines.remove(index);
        Ok(made)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mleader::MLeaderStyle;

    fn one() -> MLeader {
        MLeader::build(
            &MLeaderStyle::standard(),
            vec![Point::new(0.0, 0.0), Point::new(10.0, 10.0)],
            "Note",
        )
        .unwrap()
    }

    #[test]
    fn a_new_line_runs_from_the_arrowhead_to_where_the_landing_starts() {
        let m = one().with_leader_added(Point::new(0.0, 20.0)).unwrap();
        assert_eq!(m.lines.len(), 2);
        assert_eq!(m.lines[1], [Point::new(0.0, 20.0), Point::new(10.0, 10.0)]);
        assert!(m.validate().is_ok());
        assert!(one().with_leader_added(Point::new(10.0, 10.0)).is_none());
    }

    #[test]
    fn the_nearest_line_is_found_by_distance_to_its_segments() {
        let m = one().with_leader_added(Point::new(0.0, 20.0)).unwrap();
        assert_eq!(m.nearest_line(Point::new(4.0, 6.0)).unwrap().0, 0);
        assert_eq!(m.nearest_line(Point::new(3.0, 16.0)).unwrap().0, 1);
        assert!(one().nearest_line(Point::new(5.0, 5.0)).unwrap().1 < 1e-9);
    }

    #[test]
    fn removing_a_line_keeps_the_landing_and_the_last_line_stays() {
        let m = one().with_leader_added(Point::new(0.0, 20.0)).unwrap();
        // The first line goes: the second ends at the same place, so the
        // landing and text stay where they were.
        let left = m.with_leader_removed(0).unwrap();
        assert_eq!(left.lines.len(), 1);
        assert_eq!(left.landing_start(), m.landing_start());
        assert_eq!(left.text(), m.text());
        assert_eq!(left.with_leader_removed(0), Err(LeaderRemoval::Last));
        assert_eq!(m.with_leader_removed(5), Err(LeaderRemoval::Missing));
    }

    #[test]
    fn the_landing_line_stays_when_the_next_ends_elsewhere() {
        let mut m = one();
        m.lines
            .push(vec![Point::new(0.0, 20.0), Point::new(3.0, 12.0)]);
        assert_eq!(m.with_leader_removed(0), Err(LeaderRemoval::Landing));
        assert_eq!(m.with_leader_removed(1).unwrap().lines.len(), 1);
    }
}
