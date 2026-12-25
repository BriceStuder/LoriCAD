//! Joining the lines of a scan that were broken: two chains whose ends are
//! close and point at one another are one line with a gap in it (a faded or
//! torn stroke), so they are joined across it.

use std::collections::HashMap;

type P = (f64, f64);

/// The most rounds of joining; a line broken in many places is joined a pair
/// of its parts at a time.
const ROUNDS: usize = 8;
/// An end points at another when the way it runs is within about 45 degrees
/// of the way to it.
const AIMED: f64 = 0.7;
/// How far back from its tip an end's way is measured, in pixels.
const REACH: f64 = 3.0;

struct End {
    chain: usize,
    last: bool,
    at: P,
    /// Unit vector in the way the chain runs out of this end.
    out: P,
}

/// The way a chain runs out of its first end (`last` false) or its last.
fn heading(chain: &[P], last: bool) -> Option<P> {
    let n = chain.len();
    let tip = if last { chain[n - 1] } else { chain[0] };
    for k in 1..n {
        let p = if last { chain[n - 1 - k] } else { chain[k] };
        let d = (tip.0 - p.0, tip.1 - p.1);
        let length = d.0.hypot(d.1);
        if length >= REACH || k == n - 1 {
            return (length > 0.0).then_some((d.0 / length, d.1 / length));
        }
    }
    None
}

fn length(chain: &[P]) -> f64 {
    chain
        .windows(2)
        .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
        .sum()
}

/// Join chains across gaps of at most `gap` pixels where their ends point at
/// one another. An end joins one other end; a chain whose two ends meet is
/// closed (its last point is its first).
pub fn bridge_gaps(chains: Vec<Vec<P>>, gap: f64) -> Vec<Vec<P>> {
    let mut chains: Vec<Option<Vec<P>>> = chains.into_iter().map(Some).collect();
    for _ in 0..ROUNDS {
        let mut ends: Vec<End> = Vec::new();
        for (i, chain) in chains.iter().enumerate() {
            let Some(chain) = chain.as_ref().filter(|c| c.len() >= 2) else {
                continue;
            };
            if chain[0] == chain[chain.len() - 1] {
                continue;
            }
            for last in [false, true] {
                if let Some(out) = heading(chain, last) {
                    ends.push(End {
                        chain: i,
                        last,
                        at: if last {
                            chain[chain.len() - 1]
                        } else {
                            chain[0]
                        },
                        out,
                    });
                }
            }
        }
        let cell = gap.max(1.0);
        let key = |p: P| ((p.0 / cell).floor() as i64, (p.1 / cell).floor() as i64);
        let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (e, end) in ends.iter().enumerate() {
            grid.entry(key(end.at)).or_default().push(e);
        }
        let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
        for (i, a) in ends.iter().enumerate() {
            let (cx, cy) = key(a.at);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for &j in grid.get(&(cx + dx, cy + dy)).into_iter().flatten() {
                        if j <= i {
                            continue;
                        }
                        let b = &ends[j];
                        let d = ((b.at.0 - a.at.0), (b.at.1 - a.at.1));
                        let distance = d.0.hypot(d.1);
                        if distance > gap {
                            continue;
                        }
                        if a.chain == b.chain {
                            // The two ends of one chain: it closes, if it is
                            // long enough to be a ring and not a hook.
                            let long = chains[a.chain]
                                .as_ref()
                                .is_some_and(|c| length(c) >= 3.0 * gap);
                            if !long {
                                continue;
                            }
                        }
                        if distance > 1e-9 {
                            let to = (d.0 / distance, d.1 / distance);
                            let aimed = a.out.0 * to.0 + a.out.1 * to.1 >= AIMED
                                && -(b.out.0 * to.0 + b.out.1 * to.1) >= AIMED;
                            if !aimed {
                                continue;
                            }
                        }
                        pairs.push((distance, i, j));
                    }
                }
            }
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        let mut busy = vec![false; chains.len()];
        let mut joined = false;
        for (_, i, j) in pairs {
            let (a, b) = (&ends[i], &ends[j]);
            if busy[a.chain] || busy[b.chain] {
                continue;
            }
            busy[a.chain] = true;
            busy[b.chain] = true;
            joined = true;
            if a.chain == b.chain {
                if let Some(chain) = chains[a.chain].as_mut() {
                    let first = chain[0];
                    chain.push(first);
                }
                continue;
            }
            let (Some(mut one), Some(mut two)) = (chains[a.chain].take(), chains[b.chain].take())
            else {
                continue;
            };
            if !a.last {
                one.reverse();
            }
            if b.last {
                two.reverse();
            }
            one.extend(two);
            chains[a.chain] = Some(one);
        }
        if !joined {
            break;
        }
    }
    chains.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(x0: f64, x1: f64, y: f64) -> Vec<P> {
        (0..=(x1 - x0) as i32)
            .map(|k| (x0 + f64::from(k), y))
            .collect()
    }

    #[test]
    fn two_pieces_of_one_line_with_a_gap_are_joined() {
        let joined = bridge_gaps(vec![line(0.0, 20.0, 5.0), line(24.0, 40.0, 5.0)], 6.0);
        assert_eq!(joined.len(), 1);
        assert_eq!(joined[0].first(), Some(&(0.0, 5.0)));
        assert_eq!(joined[0].last(), Some(&(40.0, 5.0)));
    }

    #[test]
    fn pieces_given_in_either_way_round_are_joined() {
        let mut second = line(24.0, 40.0, 5.0);
        second.reverse();
        let joined = bridge_gaps(vec![second, line(0.0, 20.0, 5.0)], 6.0);
        assert_eq!(joined.len(), 1);
    }

    #[test]
    fn a_wide_gap_and_side_by_side_lines_are_left_alone() {
        let wide = bridge_gaps(vec![line(0.0, 20.0, 5.0), line(40.0, 60.0, 5.0)], 6.0);
        assert_eq!(wide.len(), 2);
        // Parallel strokes with their ends side by side are not one line.
        let beside = bridge_gaps(vec![line(0.0, 20.0, 5.0), line(0.0, 20.0, 9.0)], 6.0);
        assert_eq!(beside.len(), 2);
    }

    #[test]
    fn a_line_broken_in_two_places_is_joined_in_the_end() {
        let joined = bridge_gaps(
            vec![
                line(0.0, 10.0, 0.0),
                line(14.0, 30.0, 0.0),
                line(34.0, 50.0, 0.0),
            ],
            6.0,
        );
        assert_eq!(joined.len(), 1);
        assert_eq!(joined[0].len(), 11 + 17 + 17);
    }

    #[test]
    fn a_ring_with_a_gap_is_closed() {
        // A square of side 30, open at the middle of its top.
        let mut ring: Vec<P> = (17..=30).map(|k| (f64::from(k), 0.0)).collect();
        ring.extend((1..=30).map(|k| (30.0, f64::from(k))));
        ring.extend((1..=30).map(|k| (30.0 - f64::from(k), 30.0)));
        ring.extend((1..=30).map(|k| (0.0, 30.0 - f64::from(k))));
        ring.extend((1..=13).map(|k| (f64::from(k), 0.0)));
        let joined = bridge_gaps(vec![ring], 6.0);
        assert_eq!(joined.len(), 1);
        assert_eq!(joined[0].first(), joined[0].last(), "closed");
    }
}
