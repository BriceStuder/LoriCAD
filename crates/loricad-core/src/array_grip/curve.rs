//! The grips of a path array: see the parent module.
//!
//! A path array is where its path is, so it has no base grip. Its items sit
//! along the path from the point it is arrayed from (`anchor`, taken as the
//! path's start); it offers:
//!
//! - a grip on the last item, which sets the number of items (turning off
//!   Fill entire path), keeping the distance between them;
//! - a grip on the second item, shown with three or more and not when the
//!   items are divided over the path, which sets that distance, keeping the
//!   count (held so the last item stays on the path);
//! - when it has a distance between rows, a grip on the last row and one on
//!   the second row (three or more), on the left of the path at its start.

use std::f64::consts::FRAC_PI_2;

use super::{count_at, grip, ArrayGrip, ArrayGripKind};
use crate::array::Path;
use crate::array_layout::items_per_row;
use crate::{ArrayShape, Point};

/// The distance between items along the path, as the layout takes it.
fn step_of(shape: &ArrayShape, count: usize, path: &Path) -> f64 {
    match *shape {
        ArrayShape::Path {
            spacing, divide, ..
        } if !divide => spacing,
        _ => path.spacing_dividing(count),
    }
}

/// Where the item `s` along the path is, for an array arrayed from `anchor`.
fn item_at(path: &Path, anchor: Point, s: f64) -> Point {
    let (at, _) = path.at(s);
    let start = path.start();
    Point::new(anchor.x + at.x - start.x, anchor.y + at.y - start.y)
}

/// The unit vector rows are laid along: to the left of the path at its start.
fn rowwards(path: &Path) -> (f64, f64) {
    let direction = path.at(0.0).1 + FRAC_PI_2;
    (direction.cos(), direction.sin())
}

pub(super) fn grips(shape: &ArrayShape, anchor: Point, path: &Path) -> Vec<ArrayGrip> {
    let ArrayShape::Path {
        divide,
        rows,
        row_spacing,
        ..
    } = *shape
    else {
        return Vec::new();
    };
    use ArrayGripKind::{Items, RowSpacing, Rows, Spacing};
    let count = items_per_row(shape, Some(path));
    let step = step_of(shape, count, path);
    let mut all = Vec::new();
    if step.is_finite() && step > 1e-12 {
        let last = count.saturating_sub(1).max(1) as f64;
        all.push(grip(item_at(path, anchor, step * last), Items));
        if count >= 3 && !divide {
            all.push(grip(item_at(path, anchor, step), Spacing));
        }
    }
    if row_spacing.is_finite() && row_spacing.abs() > 1e-12 {
        let (ux, uy) = rowwards(path);
        let at = |n: f64| {
            Point::new(
                anchor.x + ux * n * row_spacing,
                anchor.y + uy * n * row_spacing,
            )
        };
        all.push(grip(at(rows.saturating_sub(1).max(1) as f64), Rows));
        if rows >= 3 {
            all.push(grip(at(1.0), RowSpacing));
        }
    }
    all
}

pub(super) fn dragged(
    shape: &ArrayShape,
    anchor: Point,
    kind: ArrayGripKind,
    to: Point,
    path: &Path,
) -> Option<ArrayShape> {
    let ArrayShape::Path {
        path: id,
        reversed,
        mut items,
        mut spacing,
        align,
        divide,
        mut fill_path,
        mut rows,
        mut row_spacing,
        tangent,
    } = *shape
    else {
        return None;
    };
    let count = items_per_row(shape, Some(path));
    let step = step_of(shape, count, path);
    // How far along the path the pointer is, with the array moved to start
    // where the path does.
    let start = path.start();
    let along = path.along_to(Point::new(
        to.x + start.x - anchor.x,
        to.y + start.y - anchor.y,
    ));
    let (ux, uy) = rowwards(path);
    let out = (to.x - anchor.x) * ux + (to.y - anchor.y) * uy;
    match kind {
        ArrayGripKind::Items => {
            let n = count_at(along, step)?;
            items = if divide {
                n
            } else {
                n.min(path.items_fitting(step))
            };
            fill_path = false;
        }
        ArrayGripKind::Spacing => {
            let gaps = if path.is_closed() {
                count
            } else {
                count.saturating_sub(1)
            };
            if divide || gaps == 0 || !(along.is_finite() && along > 1e-9) {
                return None;
            }
            spacing = along.min(path.length() / gaps as f64);
        }
        ArrayGripKind::Rows => rows = count_at(out, row_spacing)?,
        ArrayGripKind::RowSpacing => {
            if !(out.is_finite() && out.abs() > 1e-12) {
                return None;
            }
            row_spacing = out;
        }
        _ => return None,
    }
    Some(ArrayShape::Path {
        path: id,
        reversed,
        items,
        spacing,
        align,
        divide,
        fill_path,
        rows,
        row_spacing,
        tangent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Entity, EntityId};

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn near(a: Point, b: Point) -> bool {
        (a.x - b.x).hypot(a.y - b.y) < 1e-9
    }

    /// A line 20 long from the origin along x.
    fn line() -> Path {
        Path::of(&Entity::Line {
            start: p(0.0, 0.0),
            end: p(20.0, 0.0),
        })
        .unwrap()
    }

    fn shape(items: usize, divide: bool, fill_path: bool, rows: usize) -> ArrayShape {
        ArrayShape::Path {
            path: EntityId(9),
            reversed: false,
            items,
            spacing: 5.0,
            align: true,
            divide,
            fill_path,
            rows,
            row_spacing: if rows > 1 { 2.0 } else { 0.0 },
            tangent: None,
        }
    }

    fn at(all: &[ArrayGrip], kind: ArrayGripKind) -> Option<Point> {
        all.iter().find(|g| g.kind == kind).map(|g| g.at)
    }

    fn items(shape: Option<ArrayShape>) -> (usize, f64, bool) {
        let Some(ArrayShape::Path {
            items,
            spacing,
            fill_path,
            ..
        }) = shape
        else {
            panic!("a path shape");
        };
        (items, spacing, fill_path)
    }

    #[test]
    fn a_path_array_has_grips_on_its_last_and_second_items_and_no_base_grip() {
        let all = grips(&shape(4, false, false, 1), p(0.0, 3.0), &line());
        let kinds: Vec<_> = all.iter().map(|g| g.kind).collect();
        assert_eq!(kinds, [ArrayGripKind::Items, ArrayGripKind::Spacing]);
        assert!(near(at(&all, ArrayGripKind::Items).unwrap(), p(15.0, 3.0)));
        assert!(near(at(&all, ArrayGripKind::Spacing).unwrap(), p(5.0, 3.0)));
    }

    #[test]
    fn divided_items_have_no_spacing_grip_and_their_last_item_is_the_path_end() {
        let all = grips(&shape(4, true, false, 1), p(0.0, 0.0), &line());
        assert_eq!(all.len(), 1);
        assert!(near(at(&all, ArrayGripKind::Items).unwrap(), p(20.0, 0.0)));
    }

    #[test]
    fn fill_entire_path_takes_its_count_from_the_path() {
        // 20 long at 5 apart: five items, though the record says 2.
        let all = grips(&shape(2, false, true, 1), p(0.0, 0.0), &line());
        assert!(near(at(&all, ArrayGripKind::Items).unwrap(), p(20.0, 0.0)));
    }

    #[test]
    fn row_grips_lie_to_the_left_of_the_path() {
        let all = grips(&shape(4, false, false, 3), p(0.0, 0.0), &line());
        assert!(near(at(&all, ArrayGripKind::Rows).unwrap(), p(0.0, 4.0)));
        assert!(near(
            at(&all, ArrayGripKind::RowSpacing).unwrap(),
            p(0.0, 2.0)
        ));
        let Some(ArrayShape::Path {
            rows, row_spacing, ..
        }) = dragged(
            &shape(4, false, false, 3),
            p(0.0, 0.0),
            ArrayGripKind::Rows,
            p(7.0, 6.2),
            &line(),
        )
        else {
            panic!("a path shape");
        };
        assert_eq!((rows, row_spacing), (4, 2.0));
    }

    #[test]
    fn dragging_the_items_grip_sets_the_count_along_the_path_and_ends_fill() {
        let s = shape(2, false, true, 1);
        let made = dragged(&s, p(0.0, 0.0), ArrayGripKind::Items, p(11.0, 4.0), &line());
        assert_eq!(items(made), (3, 5.0, false));
        // Past the end of the path the items stop where it does.
        let far = dragged(&s, p(0.0, 0.0), ArrayGripKind::Items, p(80.0, 0.0), &line());
        assert_eq!(items(far).0, 5);
    }

    #[test]
    fn dragging_the_items_grip_of_a_divided_array_keeps_it_divided() {
        let s = shape(4, true, false, 1);
        let made = dragged(&s, p(0.0, 0.0), ArrayGripKind::Items, p(6.0, 0.0), &line());
        // Items are 6.67 apart; 6 is the first step: two items.
        assert_eq!(items(made).0, 2);
    }

    #[test]
    fn dragging_the_spacing_grip_sets_the_distance_and_keeps_the_last_item_on_the_path() {
        let s = shape(4, false, false, 1);
        let made = dragged(
            &s,
            p(0.0, 0.0),
            ArrayGripKind::Spacing,
            p(6.0, 1.0),
            &line(),
        );
        assert_eq!(items(made), (4, 6.0, false));
        // Three gaps over 20: no more than 6.67 apart.
        let far = dragged(
            &s,
            p(0.0, 0.0),
            ArrayGripKind::Spacing,
            p(15.0, 0.0),
            &line(),
        );
        assert!((items(far).1 - 20.0 / 3.0).abs() < 1e-9);
        let none = dragged(
            &s,
            p(0.0, 0.0),
            ArrayGripKind::Spacing,
            p(0.0, 5.0),
            &line(),
        );
        assert_eq!(none, None);
    }

    #[test]
    fn another_kind_of_shape_or_of_grip_changes_nothing() {
        let rect = ArrayShape::polar(p(0.0, 0.0), 4, 1.0, true);
        assert!(grips(&rect, p(0.0, 0.0), &line()).is_empty());
        let s = shape(4, false, false, 1);
        assert_eq!(
            dragged(&s, p(0.0, 0.0), ArrayGripKind::Base, p(1.0, 1.0), &line()),
            None
        );
    }
}
