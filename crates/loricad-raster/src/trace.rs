//! Finding line work in a picture: the centre lines of its dark strokes.
//!
//! The dark pixels are thinned to a one-pixel skeleton (Zhang and Suen's
//! method), the skeleton is walked into chains between its ends and
//! junctions, and each chain is simplified (Douglas and Peucker) to the
//! fewest points that stay within a tolerance of the pixels.

/// Which pixels are dark enough to be line work: lighter than `level` is
/// ground. Clear pixels are ground.
pub fn dark_mask(rgba: &[u8], width: u32, height: u32, level: u8) -> Vec<bool> {
    let n = width as usize * height as usize;
    rgba.as_chunks::<4>()
        .0
        .iter()
        .take(n)
        .map(|p| {
            let luma =
                (u32::from(p[0]) * 299 + u32::from(p[1]) * 587 + u32::from(p[2]) * 114) / 1000;
            p[3] > 0 && luma < u32::from(level)
        })
        .collect()
}

/// Thin the dark pixels to a skeleton one pixel wide, in place.
pub fn thin(mask: &mut [bool], width: u32, height: u32) {
    let (w, h) = (width as usize, height as usize);
    if w < 3 || h < 3 || mask.len() < w * h {
        return;
    }
    let mut remove: Vec<usize> = Vec::new();
    loop {
        let mut changed = false;
        for step in 0..2 {
            remove.clear();
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    let i = y * w + x;
                    if !mask[i] {
                        continue;
                    }
                    // Neighbours clockwise from the north.
                    let p = [
                        mask[i - w],
                        mask[i - w + 1],
                        mask[i + 1],
                        mask[i + w + 1],
                        mask[i + w],
                        mask[i + w - 1],
                        mask[i - 1],
                        mask[i - w - 1],
                    ];
                    let count = p.iter().filter(|b| **b).count();
                    if !(2..=6).contains(&count) {
                        continue;
                    }
                    let turns = (0..8).filter(|k| !p[*k] && p[(*k + 1) % 8]).count();
                    if turns != 1 {
                        continue;
                    }
                    let (north, east, south, west) = (p[0], p[2], p[4], p[6]);
                    let drop = if step == 0 {
                        !(north && east && south) && !(east && south && west)
                    } else {
                        !(north && east && west) && !(north && south && west)
                    };
                    if drop {
                        remove.push(i);
                    }
                }
            }
            if !remove.is_empty() {
                changed = true;
                for i in &remove {
                    mask[*i] = false;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

/// The skeleton's chains as lists of points (pixel centres, x right and y
/// down). A chain runs between two ends, two junctions or an end and a
/// junction, or round a loop. Pixels that crowd together at a crossing are
/// one junction, at their middle.
pub fn chains(skeleton: &[bool], width: u32, height: u32) -> Vec<Vec<(f64, f64)>> {
    use std::collections::HashSet;

    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || skeleton.len() < w * h {
        return Vec::new();
    }
    let neighbours = |i: usize| -> Vec<usize> {
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        let mut found = Vec::new();
        for dy in -1i64..=1 {
            for dx in -1i64..=1 {
                let (nx, ny) = (x + dx, y + dy);
                if (dx, dy) != (0, 0)
                    && nx >= 0
                    && ny >= 0
                    && (nx as usize) < w
                    && (ny as usize) < h
                    && skeleton[ny as usize * w + nx as usize]
                {
                    found.push(ny as usize * w + nx as usize);
                }
            }
        }
        found
    };
    let centre = |i: usize| ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
    let degree: Vec<usize> = (0..w * h)
        .map(|i| if skeleton[i] { neighbours(i).len() } else { 0 })
        .collect();
    // Pixels with three or more neighbours join into junctions.
    let mut group = vec![usize::MAX; w * h];
    let mut middles: Vec<(f64, f64)> = Vec::new();
    for start in 0..w * h {
        if degree[start] < 3 || group[start] != usize::MAX {
            continue;
        }
        let id = middles.len();
        let mut stack = vec![start];
        group[start] = id;
        let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
        while let Some(i) = stack.pop() {
            let (cx, cy) = centre(i);
            sx += cx;
            sy += cy;
            n += 1.0;
            for j in neighbours(i) {
                if degree[j] >= 3 && group[j] == usize::MAX {
                    group[j] = id;
                    stack.push(j);
                }
            }
        }
        middles.push((sx / n, sy / n));
    }
    let point = |i: usize| {
        if group[i] == usize::MAX {
            centre(i)
        } else {
            middles[group[i]]
        }
    };
    // A node is an end or a junction; its number tells two apart.
    let node = |i: usize| -> Option<usize> {
        if group[i] != usize::MAX {
            Some(group[i])
        } else if degree[i] == 1 {
            Some(middles.len() + i)
        } else {
            None
        }
    };
    let mut visited = vec![false; w * h];
    let mut direct: HashSet<(usize, usize)> = HashSet::new();
    let mut out: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut starts: Vec<(usize, usize)> = Vec::new();
    for i in 0..w * h {
        if node(i).is_none() {
            continue;
        }
        for first in neighbours(i) {
            // Inside one junction there is nothing to walk.
            if group[i] != usize::MAX && group[first] == group[i] {
                continue;
            }
            starts.push((i, first));
        }
    }
    for (from, first) in starts {
        let mut chain = vec![point(from)];
        let (mut previous, mut here) = (from, first);
        let mut interior = false;
        loop {
            if let Some(to) = node(here) {
                if !interior {
                    // Two nodes side by side: one two-point chain.
                    let a = node(from).unwrap_or(0);
                    if !direct.insert((a.min(to), a.max(to))) {
                        chain.clear();
                    }
                }
                if !chain.is_empty() {
                    chain.push(point(here));
                }
                break;
            }
            if !interior && visited[here] {
                chain.clear();
                break;
            }
            interior = true;
            visited[here] = true;
            chain.push(centre(here));
            let next = neighbours(here).into_iter().find(|n| *n != previous);
            let Some(next) = next else { break };
            previous = here;
            here = next;
        }
        if chain.len() >= 2 {
            out.push(chain);
        }
    }
    // Loops with no end or junction on them.
    for start in 0..w * h {
        if !skeleton[start] || visited[start] || degree[start] != 2 {
            continue;
        }
        let mut chain = vec![centre(start)];
        visited[start] = true;
        let mut previous = start;
        let mut here = neighbours(start)[0];
        while here != start && !visited[here] {
            visited[here] = true;
            chain.push(centre(here));
            let next = neighbours(here).into_iter().find(|n| *n != previous);
            let Some(next) = next else { break };
            previous = here;
            here = next;
        }
        chain.push(centre(start));
        out.push(chain);
    }
    out
}

/// Join chains that meet where only two of them end, so a corner is a bend
/// in one polyline and not the end of two. Where three or more meet (a T, a
/// cross) they stay apart. A chain that comes back to its own start is
/// closed (its first point is its last).
pub fn join_chains(chains: Vec<Vec<(f64, f64)>>) -> Vec<Vec<(f64, f64)>> {
    use std::collections::HashMap;

    let key = |p: (f64, f64)| (p.0.to_bits(), p.1.to_bits());
    let mut chains: Vec<Option<Vec<(f64, f64)>>> = chains.into_iter().map(Some).collect();
    loop {
        let mut ends: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
        for (i, chain) in chains.iter().enumerate() {
            let Some(chain) = chain else { continue };
            let (first, last) = (chain[0], chain[chain.len() - 1]);
            if key(first) != key(last) {
                ends.entry(key(first)).or_default().push(i);
                ends.entry(key(last)).or_default().push(i);
            }
        }
        let mut changed = false;
        let mut busy = vec![false; chains.len()];
        let mut nodes: Vec<_> = ends.into_iter().collect();
        nodes.sort_unstable();
        for (node, at) in nodes {
            let [a, b] = at[..] else { continue };
            if a == b || busy[a] || busy[b] {
                continue;
            }
            let (Some(mut one), Some(mut two)) = (chains[a].take(), chains[b].take()) else {
                continue;
            };
            if key(one[one.len() - 1]) != node {
                one.reverse();
            }
            if key(two[0]) != node {
                two.reverse();
            }
            one.extend(two.into_iter().skip(1));
            chains[a] = Some(one);
            busy[a] = true;
            busy[b] = true;
            changed = true;
        }
        if !changed {
            break;
        }
    }
    chains.into_iter().flatten().collect()
}

/// The points of a picture a person would snap to: the ends, corners and
/// crossings of its line work, in pixel centres (x right, y down). The dark
/// strokes (darker than `level`) are traced as `chains` joined at corners,
/// each simplified to within `tolerance` pixels, and every point that is
/// left is a feature. Strokes shorter than `least` pixels are specks.
pub fn features(
    rgba: &[u8],
    width: u32,
    height: u32,
    (level, tolerance, least): (u8, f64, f64),
) -> Vec<(f64, f64)> {
    let mut mask = dark_mask(rgba, width, height, level);
    thin(&mut mask, width, height);
    let mut found: Vec<(f64, f64)> = Vec::new();
    for chain in join_chains(chains(&mask, width, height)) {
        let length: f64 = chain
            .windows(2)
            .map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1))
            .sum();
        if length < least {
            continue;
        }
        let line = simplify(&chain, tolerance);
        // A closed chain's last point is its first.
        let take = if line.len() > 1 && line.first() == line.last() {
            line.len() - 1
        } else {
            line.len()
        };
        found.extend_from_slice(&line[..take]);
    }
    found.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    found.dedup_by(|a, b| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01);
    found
}

/// The fewest points of `line` that keep it within `tolerance` of the
/// original (Douglas and Peucker). The ends always stay.
pub fn simplify(line: &[(f64, f64)], tolerance: f64) -> Vec<(f64, f64)> {
    if line.len() < 3 {
        return line.to_vec();
    }
    let mut keep = vec![false; line.len()];
    keep[0] = true;
    keep[line.len() - 1] = true;
    let mut stack = vec![(0usize, line.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (mut far, mut at) = (0.0f64, a);
        for (i, p) in line.iter().enumerate().take(b).skip(a + 1) {
            let d = distance_to_segment(*p, line[a], line[b]);
            if d > far {
                far = d;
                at = i;
            }
        }
        if far > tolerance {
            keep[at] = true;
            stack.push((a, at));
            stack.push((at, b));
        }
    }
    line.iter()
        .zip(keep)
        .filter_map(|(p, k)| k.then_some(*p))
        .collect()
}

fn distance_to_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length2 = dx * dx + dy * dy;
    if length2 == 0.0 {
        return (p.0 - a.0).hypot(p.1 - a.1);
    }
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length2).clamp(0.0, 1.0);
    (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(rows: &[&str]) -> (Vec<bool>, u32, u32) {
        let h = rows.len() as u32;
        let w = rows[0].len() as u32;
        (
            rows.iter()
                .flat_map(|r| r.chars().map(|c| c == '#'))
                .collect(),
            w,
            h,
        )
    }

    #[test]
    fn a_thick_line_thins_to_one_pixel_along_its_middle() {
        let rows: Vec<String> = (0..9)
            .map(|y| {
                if (3..=5).contains(&y) {
                    "#".repeat(20)
                } else {
                    ".".repeat(20)
                }
            })
            .collect();
        let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
        let (mut m, w, h) = mask(&refs);
        thin(&mut m, w, h);
        // Every column keeps a pixel in the middle row or next to it, and none far off.
        for x in 2..18 {
            let rows_on: Vec<usize> = (0..9).filter(|y| m[y * 20 + x]).collect();
            assert_eq!(rows_on.len(), 1, "column {x}: {rows_on:?}");
            assert_eq!(rows_on[0], 4, "column {x}");
        }
    }

    #[test]
    fn a_line_is_one_chain_between_its_ends() {
        let (m, w, h) = mask(&["..........", ".########.", ".........."]);
        let found = chains(&m, w, h);
        assert_eq!(found.len(), 1);
        let line = &found[0];
        assert_eq!(line.len(), 8);
        let ends = [line[0], line[7]];
        assert!(ends.contains(&(1.5, 1.5)) && ends.contains(&(8.5, 1.5)));
    }

    #[test]
    fn a_cross_gives_four_arms_that_meet_at_its_middle() {
        let (m, w, h) = mask(&[
            "....#....",
            "....#....",
            "....#....",
            "....#....",
            "#########",
            "....#....",
            "....#....",
            "....#....",
            "....#....",
        ]);
        let found = chains(&m, w, h);
        assert_eq!(found.len(), 4, "{found:?}");
        assert!(
            found.iter().all(|c| c.contains(&(4.5, 4.5))),
            "each arm reaches the middle"
        );
    }

    #[test]
    fn a_ring_with_no_ends_is_one_closed_chain() {
        let (m, w, h) = mask(&[
            "........", "..####..", ".#....#.", ".#....#.", ".#....#.", "..####..", "........",
        ]);
        let found = chains(&m, w, h);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].len() >= 12);
    }

    #[test]
    fn simplifying_keeps_the_corners_and_drops_the_straight_runs() {
        let l: Vec<(f64, f64)> = (0..=10)
            .map(|x| (f64::from(x), 0.0))
            .chain((1..=10).map(|y| (10.0, f64::from(y))))
            .collect();
        let s = simplify(&l, 0.5);
        assert_eq!(s, vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]);
        assert_eq!(simplify(&[(0.0, 0.0), (1.0, 1.0)], 1.0).len(), 2);
    }

    #[test]
    fn chains_meeting_at_a_corner_join_and_a_t_does_not() {
        let corner = join_chains(vec![
            vec![(0.0, 0.0), (5.0, 0.0)],
            vec![(5.0, 0.0), (5.0, 5.0)],
        ]);
        assert_eq!(corner, vec![vec![(0.0, 0.0), (5.0, 0.0), (5.0, 5.0)]]);
        // Either way round, and three meeting at a point stay three.
        let turned = join_chains(vec![
            vec![(5.0, 0.0), (0.0, 0.0)],
            vec![(5.0, 0.0), (5.0, 5.0)],
        ]);
        assert_eq!(turned.len(), 1);
        assert_eq!(turned[0].len(), 3);
        let t = join_chains(vec![
            vec![(0.0, 0.0), (5.0, 0.0)],
            vec![(5.0, 0.0), (10.0, 0.0)],
            vec![(5.0, 0.0), (5.0, 5.0)],
        ]);
        assert_eq!(t.len(), 3);
    }

    #[test]
    fn four_chains_round_a_rectangle_become_one_closed_chain() {
        let square = join_chains(vec![
            vec![(0.0, 0.0), (9.0, 0.0)],
            vec![(9.0, 0.0), (9.0, 9.0)],
            vec![(9.0, 9.0), (0.0, 9.0)],
            vec![(0.0, 9.0), (0.0, 0.0)],
        ]);
        assert_eq!(square.len(), 1, "{square:?}");
        let line = &square[0];
        assert_eq!(line.first(), line.last(), "closed");
        assert_eq!(line.len(), 5);
    }

    #[test]
    fn a_rectangle_has_its_four_corners_as_features() {
        let (w, h) = (60usize, 40usize);
        let mut rgba = vec![255u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let edge = (5..=54).contains(&x)
                    && (5..=34).contains(&y)
                    && (x == 5 || x == 54 || y == 5 || y == 34);
                if edge {
                    rgba[(y * w + x) * 4..(y * w + x) * 4 + 3].fill(0);
                }
            }
        }
        let found = features(&rgba, w as u32, h as u32, (128, 1.5, 4.0));
        assert_eq!(found.len(), 4, "{found:?}");
        for corner in [(5.5, 5.5), (54.5, 5.5), (54.5, 34.5), (5.5, 34.5)] {
            assert!(
                found
                    .iter()
                    .any(|p| (p.0 - corner.0).abs() < 1.1 && (p.1 - corner.1).abs() < 1.1),
                "{corner:?} in {found:?}"
            );
        }
    }

    #[test]
    fn dark_pixels_are_the_line_work() {
        let rgba = [
            0u8, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 0, 100, 100, 100, 255,
        ];
        assert_eq!(dark_mask(&rgba, 4, 1, 128), [true, false, false, true]);
    }
}
