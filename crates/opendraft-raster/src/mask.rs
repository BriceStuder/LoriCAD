//! Which pixels of a picture lie inside a polygon, for a clip boundary.

/// For a `width` by `height` grid of pixels, whether each pixel's centre is
/// inside `polygon` by the even-odd rule. The polygon is in the grid's own
/// coordinates: x to the right, y down, a pixel at (column, row) having its
/// centre at (column + 0.5, row + 0.5). Rows run from the top, as the
/// pixels of a picture do. A polygon of fewer than three points holds nothing.
pub fn polygon_mask(width: u32, height: u32, polygon: &[(f64, f64)]) -> Vec<bool> {
    let (w, h) = (width as usize, height as usize);
    let mut mask = vec![false; w * h];
    if polygon.len() < 3 || w == 0 || h == 0 {
        return mask;
    }
    let mut crossings: Vec<f64> = Vec::new();
    for row in 0..h {
        let y = row as f64 + 0.5;
        crossings.clear();
        for (i, a) in polygon.iter().enumerate() {
            let b = polygon[(i + 1) % polygon.len()];
            // Half-open, so a vertex exactly on the row is counted once.
            if (a.1 <= y) != (b.1 <= y) {
                crossings.push(a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1));
            }
        }
        crossings.sort_by(f64::total_cmp);
        for pair in crossings.as_chunks::<2>().0 {
            // Pixels whose centre lies in [pair[0], pair[1]).
            let from = (pair[0] - 0.5).ceil().max(0.0) as usize;
            let to = ((pair[1] - 0.5).ceil().max(0.0) as usize).min(w);
            if from < to {
                mask[row * w + from..row * w + to].fill(true);
            }
        }
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(mask: &[bool], width: usize) -> Vec<String> {
        mask.chunks(width)
            .map(|r| r.iter().map(|on| if *on { '#' } else { '.' }).collect())
            .collect()
    }

    #[test]
    fn a_rectangle_covers_the_pixels_whose_centres_it_holds() {
        let mask = polygon_mask(6, 4, &[(1.0, 1.0), (5.0, 1.0), (5.0, 3.0), (1.0, 3.0)]);
        assert_eq!(rows(&mask, 6), ["......", ".####.", ".####.", "......"]);
    }

    #[test]
    fn a_triangle_narrows_towards_its_point() {
        let mask = polygon_mask(8, 4, &[(0.0, 4.0), (8.0, 4.0), (4.0, 0.0)]);
        let counts: Vec<usize> = mask
            .chunks(8)
            .map(|r| r.iter().filter(|b| **b).count())
            .collect();
        assert!(counts.windows(2).all(|w| w[0] < w[1]), "{counts:?}");
    }

    #[test]
    fn a_bow_tie_is_even_odd_and_a_line_holds_nothing() {
        // Two triangles meeting at a point: both lobes are inside.
        let bow = polygon_mask(8, 8, &[(0.0, 0.0), (8.0, 8.0), (8.0, 0.0), (0.0, 8.0)]);
        assert!(bow[8] && bow[8 + 7] && !bow[8 + 4]);
        assert!(polygon_mask(4, 4, &[(0.0, 0.0), (4.0, 4.0)])
            .iter()
            .all(|b| !b));
    }

    #[test]
    fn a_polygon_beyond_the_grid_is_cut_at_its_edge() {
        let mask = polygon_mask(
            4,
            2,
            &[(-10.0, -10.0), (10.0, -10.0), (10.0, 10.0), (-10.0, 10.0)],
        );
        assert!(mask.iter().all(|b| *b));
    }
}
