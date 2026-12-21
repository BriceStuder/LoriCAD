//! Hatches on a plot: a pattern as its strokes, a solid fill as filled
//! polygons (outer loops counter-clockwise and islands clockwise, which the
//! non-zero rule of `PlotFill` fills the same as even-odd), a gradient as
//! bands of flat colour.

use crate::hatch::{HatchEntity, HatchError, HatchFill, HatchLimits, Shade};
use crate::plot::PlotError;
use crate::plot_text::clip_polygon;
use crate::{Bounds, Point};

fn failed(why: HatchError) -> PlotError {
    match why {
        HatchError::TooDense { .. } => PlotError::HatchTooDense,
        // A hatch that cannot be followed is left off the sheet.
        _ => PlotError::HatchTooDense,
    }
}

/// The pattern's strokes as open paths, dots as very short ones.
pub(crate) fn strokes(
    h: &HatchEntity,
    tolerance: f64,
) -> Result<Vec<(Vec<Point>, bool)>, PlotError> {
    if !matches!(h.fill, HatchFill::Pattern(_)) {
        return Ok(Vec::new());
    }
    let done = match h.evaluate(tolerance, &HatchLimits::default()) {
        Ok(done) => done,
        // A hatch whose boundary is broken is skipped, as on screen.
        Err(HatchError::TooDense { .. }) => return Err(PlotError::HatchTooDense),
        Err(_) => return Ok(Vec::new()),
    };
    let mut paths: Vec<(Vec<Point>, bool)> = done
        .strokes
        .iter()
        .map(|s| (vec![s[0], s[1]], false))
        .collect();
    paths.extend(
        done.dots
            .iter()
            .map(|d| (vec![*d, Point::new(d.x + tolerance, d.y)], false)),
    );
    Ok(paths)
}

/// The polygons of a solid or gradient fill (nothing for a pattern), each
/// with its colour: `None` for the object's own (a solid fill).
pub(crate) fn fill(h: &HatchEntity, tolerance: f64) -> Result<Option<Pieces>, PlotError> {
    if matches!(h.fill, HatchFill::Pattern(_)) {
        return Ok(None);
    }
    let done = match h.evaluate(tolerance, &HatchLimits::default()) {
        Ok(done) => done,
        Err(HatchError::TooDense { .. }) => {
            return Err(failed(HatchError::TooDense {
                estimated: 0,
                limit: 0,
            }))
        }
        Err(_) => return Ok(None),
    };
    let shade = match &h.fill {
        HatchFill::Gradient(g) => Shade::new(g, &done.fill),
        _ => None,
    };
    Ok(Some(match shade {
        Some(shade) => bands(&shade, &done.fill),
        None => vec![(done.fill, None)],
    }))
}

/// Filled polygons and their colour.
pub(crate) type Pieces = Vec<(Vec<Vec<Point>>, Option<[u8; 3]>)>;

/// A gradient as flat bands: its box is cut into cells (strips for the
/// kinds that change one way only), each cell's part of the area takes the
/// colour at the cell's middle, and the cells of one colour make one fill.
/// Each cell reaches a quarter of a cell into the next ones up and along
/// (inside the area still), so no hairline of paper shows between fills
/// where a viewer smooths their edges.
fn bands(shade: &Shade, fill: &[Vec<Point>]) -> Pieces {
    let boxed: Vec<Vec<Point>> = fill
        .iter()
        .map(|c| c.iter().map(|p| shade.to_box(*p)).collect())
        .collect();
    let (along, across) = shade.cells();
    let mut by_colour: Vec<([u8; 3], Vec<Vec<Point>>)> = Vec::new();
    for i in 0..along {
        for j in 0..across {
            let [x0, x1] = [i, i + 1].map(|k| k as f64 / along as f64);
            let [y0, y1] = [j, j + 1].map(|k| k as f64 / across as f64);
            let reach = [0.25 / along as f64, 0.25 / across as f64];
            let far = Point::new(x1 + reach[0], y1 + reach[1]);
            let cell = Bounds::from_points(Point::new(x0, y0), far);
            let pieces: Vec<Vec<Point>> = boxed
                .iter()
                .map(|c| clip_polygon(c, &cell))
                .filter(|c| c.len() >= 3)
                .map(|c| c.into_iter().map(|b| shade.from_box(b)).collect())
                .collect();
            if pieces.is_empty() {
                continue;
            }
            let middle = shade.from_box(Point::new((x0 + x1) / 2.0, (y0 + y1) / 2.0));
            let rgb = shade.color_at(middle);
            match by_colour.iter_mut().find(|(c, _)| *c == rgb) {
                Some((_, contours)) => contours.extend(pieces),
                None => by_colour.push((rgb, pieces)),
            }
        }
    }
    by_colour
        .into_iter()
        .map(|(rgb, contours)| (contours, Some(rgb)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hatch::{HatchBoundary, HatchGradient, HatchLoop, HatchLoopFlags, HatchPolyline};

    fn square(x: f64, side: f64, clockwise: bool) -> HatchLoop {
        let mut vertices = vec![
            Point::new(x, x),
            Point::new(x + side, x),
            Point::new(x + side, x + side),
            Point::new(x, x + side),
        ];
        if clockwise {
            vertices.reverse();
        }
        HatchLoop {
            flags: HatchLoopFlags(HatchLoopFlags::POLYLINE),
            boundary: HatchBoundary::Polyline(HatchPolyline {
                vertices,
                bulges: Vec::new(),
                closed: true,
            }),
            sources: Vec::new(),
        }
    }

    fn gradient(name: &str) -> HatchFill {
        HatchFill::Gradient(HatchGradient {
            name: name.to_owned(),
            angle: 0.0,
            shift: 0.0,
            one_color: false,
            tint: 0.0,
            colors: vec![(0.0, [0, 0, 255]), (1.0, [255, 255, 0])],
        })
    }

    fn area(pieces: &Pieces) -> f64 {
        pieces
            .iter()
            .flat_map(|(contours, _)| contours)
            .map(|c| {
                let n = c.len();
                (0..n)
                    .map(|i| c[i].x * c[(i + 1) % n].y - c[(i + 1) % n].x * c[i].y)
                    .sum::<f64>()
                    / 2.0
            })
            .sum()
    }

    /// Whether every corner lies in the 10 square.
    fn cut_square(pieces: &Pieces) -> bool {
        let inside = |v: f64| (-1e-9..=10.0 + 1e-9).contains(&v);
        (pieces.iter().flat_map(|(c, _)| c).flatten()).all(|p| inside(p.x) && inside(p.y))
    }

    #[test]
    fn a_gradient_plots_as_bands_that_cover_its_area() {
        for name in ["LINEAR", "INVHEMISPHERICAL"] {
            // A 10 square with a 4 square island.
            let loops = vec![square(0.0, 10.0, false), square(3.0, 4.0, true)];
            let h = HatchEntity::new(loops, gradient(name));
            let pieces = fill(&h, 1e-3).unwrap().unwrap();
            assert!(pieces.len() > 20, "{name}: {}", pieces.len());
            assert!(pieces.iter().all(|(_, rgb)| rgb.is_some()));
            // The island's pieces count against the square's (they turn the
            // other way); the cells overlap by a quarter of a cell, so the
            // sum is more than the area and under twice it.
            let (sum, cut) = (area(&pieces), cut_square(&pieces));
            assert!(sum > 84.0 && sum < 2.0 * 84.0, "{name}: {sum}");
            assert!(cut, "{name}");
        }
    }

    #[test]
    fn a_solid_plots_in_its_own_colour() {
        let h = HatchEntity::new(vec![square(0.0, 10.0, false)], HatchFill::Solid);
        let pieces = fill(&h, 1e-3).unwrap().unwrap();
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].1, None);
    }
}
