//! Laying an array out: the one place that turns an array's shape into where
//! each of its items goes. The commands that make an array, ARRAYEDIT and
//! (later) the grips only change a [`ArrayShape`] and ask for the layout again.
//!
//! Items are numbered in layout order, rows first: item 0 is the objects
//! themselves, and in a polar or path array of several rows the first row's
//! items come before the second's.

use std::f64::consts::FRAC_PI_2;

use crate::array::{self, Path, Placement, MAX_ITEMS};
use crate::{ArrayShape, ItemChange, ItemOverride, Point};

/// How many items one row of the array has: columns of a rectangular array,
/// the items of one ring or one line. `path` is the curve of a path array,
/// run the way the array runs; without it a path array has the count it was
/// given.
pub fn items_per_row(shape: &ArrayShape, path: Option<&Path>) -> usize {
    match *shape {
        ArrayShape::Rectangular { columns, .. } => columns,
        ArrayShape::Polar { items, .. } => items,
        ArrayShape::Path {
            items,
            spacing,
            divide,
            fill_path,
            ..
        } => match path {
            Some(path) if fill_path && !divide => path.items_fitting(spacing),
            _ => items,
        },
    }
}

/// How many rows the array has.
pub fn rows(shape: &ArrayShape) -> usize {
    match *shape {
        ArrayShape::Rectangular { rows, .. }
        | ArrayShape::Polar { rows, .. }
        | ArrayShape::Path { rows, .. } => rows,
    }
}

/// Every item of the array, the objects themselves first. `base` is the point
/// a polar array's items are kept from when they do not turn. `path` is the
/// curve of a path array, already run from the end it starts at (it is needed
/// for that kind, and for no other). `None` when a count is 0 or too big, a
/// number is not a number, or a path array has no path.
pub fn layout(shape: &ArrayShape, base: Point, path: Option<&Path>) -> Option<Vec<Placement>> {
    let rows = rows(shape);
    let per_row = items_per_row(shape, path);
    let total = per_row.checked_mul(rows)?;
    if rows == 0 || per_row == 0 || total > MAX_ITEMS {
        return None;
    }
    match *shape {
        ArrayShape::Rectangular {
            columns,
            rows,
            column_spacing,
            row_spacing,
            ccs,
        } => {
            let items = array::rectangular(columns, rows, column_spacing, row_spacing)?;
            Some(
                items
                    .into_iter()
                    .map(|p| Placement {
                        offset: ccs.vector_to_world(p.offset),
                        ..p
                    })
                    .collect(),
            )
        }
        ArrayShape::Polar {
            center,
            items,
            fill,
            rotate,
            rows,
            row_spacing,
        } => {
            if !row_spacing.is_finite() {
                return None;
            }
            let ring = array::polar(center, base, items, fill, rotate)?;
            let (dx, dy) = (base.x - center.x, base.y - center.y);
            let out = dx.hypot(dy);
            // The way out from the centre through the base point.
            let (ux, uy) = if out > 1e-12 {
                (dx / out, dy / out)
            } else {
                (1.0, 0.0)
            };
            let mut all = Vec::with_capacity(total);
            for row in 0..rows {
                let step = row as f64 * row_spacing;
                let (sx, sy) = (ux * step, uy * step);
                for (k, item) in ring.iter().enumerate() {
                    let angle = array::polar_step(items, fill) * k as f64;
                    let shift = Point::new(sx, sy).rotated(Point::new(0.0, 0.0), angle);
                    all.push(Placement {
                        offset: Point::new(item.offset.x + shift.x, item.offset.y + shift.y),
                        ..*item
                    });
                }
            }
            Some(all)
        }
        ArrayShape::Path {
            items: _,
            spacing,
            align,
            divide,
            rows,
            row_spacing,
            tangent,
            ..
        } => {
            let path = path?;
            if !row_spacing.is_finite() {
                return None;
            }
            let count = per_row;
            let spacing = if divide {
                path.spacing_dividing(count)
            } else {
                spacing
            };
            let line = path.array(count, spacing, align, tangent)?;
            let start_direction = path.at(0.0).1;
            let mut all = Vec::with_capacity(total);
            for row in 0..rows {
                let step = row as f64 * row_spacing;
                for (k, item) in line.iter().enumerate() {
                    // Rows lie to the left of the path, turning with it when
                    // the items do.
                    let direction = if align {
                        path.at(spacing * k as f64).1
                    } else {
                        start_direction
                    } + FRAC_PI_2;
                    all.push(Placement {
                        offset: Point::new(
                            item.offset.x + step * direction.cos(),
                            item.offset.y + step * direction.sin(),
                        ),
                        ..*item
                    });
                }
            }
            Some(all)
        }
    }
}

/// `items` with what was done by hand to single items: `None` for an item that
/// was erased. Item 0, the objects themselves, is not changed.
pub fn with_overrides(items: Vec<Placement>, overrides: &[ItemOverride]) -> Vec<Option<Placement>> {
    let mut all: Vec<Option<Placement>> = items.into_iter().map(Some).collect();
    for o in overrides.iter().filter(|o| o.index > 0) {
        if let Some(slot) = all.get_mut(o.index) {
            *slot = match o.change {
                ItemChange::Erased => None,
                ItemChange::Placed(p) => Some(p),
            };
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{PI, TAU};

    use super::*;
    use crate::{Ccs, Entity, EntityId};

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn close(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
    }

    fn rect(columns: usize, rows: usize, ccs: Ccs) -> ArrayShape {
        ArrayShape::Rectangular {
            columns,
            rows,
            column_spacing: 10.0,
            row_spacing: 5.0,
            ccs,
        }
    }

    fn polar_rows(rows: usize, rotate: bool) -> ArrayShape {
        ArrayShape::Polar {
            center: p(0.0, 0.0),
            items: 4,
            fill: TAU,
            rotate,
            rows,
            row_spacing: 3.0,
        }
    }

    fn along_x() -> Path {
        Path::of(&Entity::Line {
            start: p(0.0, 0.0),
            end: p(30.0, 0.0),
        })
        .unwrap()
    }

    fn path_shape(rows: usize, divide: bool, fill_path: bool) -> ArrayShape {
        ArrayShape::Path {
            path: EntityId(1),
            reversed: false,
            items: 3,
            spacing: 10.0,
            align: true,
            divide,
            fill_path,
            rows,
            row_spacing: 2.0,
            tangent: None,
        }
    }

    #[test]
    fn a_rectangular_layout_follows_the_coordinate_system_it_was_made_in() {
        let turned = Ccs::new(p(0.0, 0.0), PI / 2.0);
        let all = layout(&rect(2, 2, turned), p(0.0, 0.0), None).unwrap();
        assert_eq!(all.len(), 4);
        assert!(close(all[1].offset, p(0.0, 10.0)), "a column goes up");
        assert!(close(all[2].offset, p(-5.0, 0.0)), "a row goes left");
        assert!(layout(&rect(0, 2, Ccs::default()), p(0.0, 0.0), None).is_none());
    }

    #[test]
    fn one_ring_is_the_polar_array_there_always_was() {
        let shape = polar_rows(1, true);
        let all = layout(&shape, p(1.0, 0.0), None).unwrap();
        let old = array::polar(p(0.0, 0.0), p(1.0, 0.0), 4, TAU, true).unwrap();
        assert_eq!(all, old);
    }

    #[test]
    fn polar_rings_lie_further_out_along_the_way_from_the_centre_to_the_base() {
        let base = p(10.0, 0.0);
        let all = layout(&polar_rows(2, true), base, None).unwrap();
        assert_eq!(all.len(), 8);
        // The base point of ring 1, item 0, is 3 further out; of item 1, which
        // has turned a quarter, 3 further out along y.
        assert!(close(all[4].apply_point(base), p(13.0, 0.0)));
        assert!(close(all[5].apply_point(base), p(0.0, 13.0)));
        let kept = layout(&polar_rows(2, false), base, None).unwrap();
        assert!(close(kept[5].apply_point(base), p(0.0, 13.0)));
        assert!(
            close(kept[5].apply_point(p(11.0, 0.0)), p(1.0, 13.0)),
            "not turned"
        );
    }

    #[test]
    fn path_rows_lie_to_the_left_and_the_count_may_follow_the_path() {
        let path = along_x();
        let all = layout(&path_shape(2, false, false), p(0.0, 0.0), Some(&path)).unwrap();
        assert_eq!(all.len(), 6);
        assert!(close(all[1].offset, p(10.0, 0.0)));
        assert!(close(all[3].offset, p(0.0, 2.0)), "row 1, item 0");
        assert!(close(all[5].offset, p(20.0, 2.0)));
        // 30 long at 10 apart: 4 fit, so the count follows the path, not 3.
        let filled = layout(&path_shape(1, false, true), p(0.0, 0.0), Some(&path)).unwrap();
        assert_eq!(filled.len(), 4);
        // Divide spreads its items over the path whatever spacing was stored.
        let divided = layout(&path_shape(1, true, false), p(0.0, 0.0), Some(&path)).unwrap();
        assert!(close(divided[2].offset, p(30.0, 0.0)));
        assert!(layout(&path_shape(1, false, false), p(0.0, 0.0), None).is_none());
    }

    #[test]
    fn a_layout_too_big_or_with_no_rows_is_refused() {
        assert!(layout(&polar_rows(0, true), p(1.0, 0.0), None).is_none());
        let mut shape = polar_rows(1, true);
        if let ArrayShape::Polar { items, rows, .. } = &mut shape {
            (*items, *rows) = (MAX_ITEMS, 2);
        }
        assert!(layout(&shape, p(1.0, 0.0), None).is_none());
    }

    #[test]
    fn what_was_done_to_an_item_is_kept_and_the_objects_themselves_are_left_alone() {
        let all = layout(&rect(3, 1, Ccs::default()), p(0.0, 0.0), None).unwrap();
        let there = Placement {
            offset: p(1.0, 1.0),
            ..Placement::STAY
        };
        let kept = with_overrides(
            all,
            &[
                ItemOverride {
                    index: 0,
                    change: ItemChange::Erased,
                },
                ItemOverride {
                    index: 1,
                    change: ItemChange::Placed(there),
                },
                ItemOverride {
                    index: 2,
                    change: ItemChange::Erased,
                },
                ItemOverride {
                    index: 9,
                    change: ItemChange::Erased,
                },
            ],
        );
        assert_eq!(kept.len(), 3);
        assert_eq!(kept[0], Some(Placement::STAY));
        assert_eq!(kept[1], Some(there));
        assert_eq!(kept[2], None);
    }
}
