//! The properties of an array that the Array tab shows and edits: counts,
//! distances, angles and switches, read from and set on an [`ArrayShape`].
//! Pure, like `array_grip`: the tab turns a change into a new shape and a
//! command lays the array out again.
//!
//! Which properties a shape has depends on its kind: columns and the two
//! distances for a rectangular array; items, the angle between them, the angle
//! filled and whether they turn for a polar one; items, the distance between
//! them, whether they follow the path and whether they are divided over it for
//! a path one. Every kind has rows and a distance between rows.

use std::f64::consts::TAU;

use crate::array::{polar_step, Path, MAX_ITEMS};
use crate::ArrayShape;

/// One thing about an array the tab can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrayProp {
    /// Columns of a rectangular array.
    Columns,
    /// Items of a polar or path array.
    Items,
    /// Rows of any array.
    Rows,
    /// Distance between columns.
    ColumnSpacing,
    /// Distance between rows.
    RowSpacing,
    /// Angle between the items of a polar array, or the distance between the
    /// items of a path array.
    Between,
    /// Angle a polar array fills.
    Fill,
    /// Whether the items of a polar array turn as they go round.
    Rotate,
    /// Whether the items of a path array turn with the path.
    Align,
    /// Whether the items of a path array are divided over the path rather
    /// than measured along it.
    Divide,
    /// Whether the items of a path array fill the path's whole length, their
    /// count following it.
    FillPath,
}

/// The value of a property.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PropValue {
    Count(usize),
    Distance(f64),
    /// Radians.
    Angle(f64),
    Flag(bool),
}

/// The three kinds of array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrayKind {
    Rectangular,
    Polar,
    Path,
}

/// The kind of `shape`.
pub fn kind(shape: &ArrayShape) -> ArrayKind {
    match shape {
        ArrayShape::Rectangular { .. } => ArrayKind::Rectangular,
        ArrayShape::Polar { .. } => ArrayKind::Polar,
        ArrayShape::Path { .. } => ArrayKind::Path,
    }
}

/// The properties `shape` has, in the order the tab shows them.
pub fn props(shape: &ArrayShape) -> &'static [ArrayProp] {
    use ArrayProp::*;
    match shape {
        ArrayShape::Rectangular { .. } => &[Columns, ColumnSpacing, Rows, RowSpacing],
        ArrayShape::Polar { .. } => &[Items, Between, Fill, Rows, RowSpacing, Rotate],
        ArrayShape::Path { .. } => &[Items, Between, Rows, RowSpacing, Align, Divide, FillPath],
    }
}

/// The value of `prop` for `shape`; `None` when its kind has no such thing.
/// `path` is the curve of a path array, which gives the distance between
/// items of a divided one (that is not stored).
pub fn value(shape: &ArrayShape, prop: ArrayProp, path: Option<&Path>) -> Option<PropValue> {
    use ArrayProp as P;
    use PropValue::{Angle, Count, Distance, Flag};
    Some(match (*shape, prop) {
        (ArrayShape::Rectangular { columns, .. }, P::Columns) => Count(columns),
        (ArrayShape::Rectangular { column_spacing, .. }, P::ColumnSpacing) => {
            Distance(column_spacing)
        }
        (
            ArrayShape::Path {
                spacing,
                divide: false,
                fill_path: true,
                ..
            },
            P::Items,
        ) if path.is_some() => Count(path.map_or(1, |p| p.items_fitting(spacing))),
        (ArrayShape::Polar { items, .. } | ArrayShape::Path { items, .. }, P::Items) => {
            Count(items)
        }
        (
            ArrayShape::Rectangular { rows, .. }
            | ArrayShape::Polar { rows, .. }
            | ArrayShape::Path { rows, .. },
            P::Rows,
        ) => Count(rows),
        (
            ArrayShape::Rectangular { row_spacing, .. }
            | ArrayShape::Polar { row_spacing, .. }
            | ArrayShape::Path { row_spacing, .. },
            P::RowSpacing,
        ) => Distance(row_spacing),
        (ArrayShape::Polar { items, fill, .. }, P::Between) => Angle(polar_step(items, fill)),
        (ArrayShape::Polar { fill, .. }, P::Fill) => Angle(fill),
        (ArrayShape::Polar { rotate, .. }, P::Rotate) => Flag(rotate),
        (
            ArrayShape::Path {
                spacing,
                divide,
                items,
                ..
            },
            P::Between,
        ) => Distance(match (divide, path) {
            (true, Some(path)) => path.spacing_dividing(items),
            _ => spacing,
        }),
        (ArrayShape::Path { align, .. }, P::Align) => Flag(align),
        (ArrayShape::Path { divide, .. }, P::Divide) => Flag(divide),
        (ArrayShape::Path { fill_path, .. }, P::FillPath) => Flag(fill_path),
        _ => return None,
    })
}

fn count_ok(n: usize) -> bool {
    (1..=MAX_ITEMS).contains(&n)
}

fn distance_ok(d: f64) -> bool {
    d.is_finite()
}

/// `shape` with `prop` set to `to`. `None` when the kind has no such
/// property, the value is the wrong sort, or the array could not be laid out
/// with it (a count of 0, a distance that is not a number, a polar array that
/// goes round more than once). `path` is the curve of a path array.
///
/// Setting a count of a path array ends Fill entire path; setting the
/// distance between items of a divided path array measures them again.
pub fn with(
    shape: &ArrayShape,
    prop: ArrayProp,
    to: PropValue,
    path: Option<&Path>,
) -> Option<ArrayShape> {
    use ArrayProp as P;
    use PropValue::{Angle, Count, Distance, Flag};
    let mut s = *shape;
    match (&mut s, prop, to) {
        (ArrayShape::Rectangular { columns, .. }, P::Columns, Count(n)) if count_ok(n) => {
            *columns = n;
        }
        (ArrayShape::Rectangular { column_spacing, .. }, P::ColumnSpacing, Distance(d))
            if distance_ok(d) =>
        {
            *column_spacing = d;
        }
        (ArrayShape::Polar { items, .. }, P::Items, Count(n)) if count_ok(n) => *items = n,
        (
            ArrayShape::Path {
                items, fill_path, ..
            },
            P::Items,
            Count(n),
        ) if count_ok(n) => {
            *items = n;
            *fill_path = false;
        }
        (ArrayShape::Rectangular { rows, .. }, P::Rows, Count(n))
        | (ArrayShape::Polar { rows, .. }, P::Rows, Count(n))
        | (ArrayShape::Path { rows, .. }, P::Rows, Count(n))
            if count_ok(n) =>
        {
            *rows = n;
        }
        (ArrayShape::Rectangular { row_spacing, .. }, P::RowSpacing, Distance(d))
        | (ArrayShape::Polar { row_spacing, .. }, P::RowSpacing, Distance(d))
        | (ArrayShape::Path { row_spacing, .. }, P::RowSpacing, Distance(d))
            if distance_ok(d) =>
        {
            *row_spacing = d;
        }
        (ArrayShape::Polar { items, fill, .. }, P::Between, Angle(step)) => {
            if !step.is_finite() || step == 0.0 {
                return None;
            }
            // A step that fits the circle exactly spaces the items round it.
            let round = (step * *items as f64).abs() - TAU;
            *fill = if round.abs() < 1e-9 {
                TAU * step.signum()
            } else {
                step * (*items).saturating_sub(1).max(1) as f64
            };
            if fill.abs() > TAU + 1e-9 {
                return None;
            }
        }
        (ArrayShape::Polar { fill, .. }, P::Fill, Angle(a))
            if a.is_finite() && a != 0.0 && a.abs() <= TAU + 1e-9 =>
        {
            *fill = a;
        }
        (ArrayShape::Polar { rotate, .. }, P::Rotate, Flag(on)) => *rotate = on,
        (
            ArrayShape::Path {
                spacing, divide, ..
            },
            P::Between,
            Distance(d),
        ) if d.is_finite() && d > 1e-12 => {
            // Setting the distance measures the items along the path.
            *spacing = d;
            *divide = false;
        }
        (ArrayShape::Path { align, .. }, P::Align, Flag(on)) => *align = on,
        (
            ArrayShape::Path {
                fill_path, divide, ..
            },
            P::FillPath,
            Flag(on),
        ) => {
            *fill_path = on;
            // Divide spreads a fixed count; filling measures.
            *divide = *divide && !on;
        }
        (
            ArrayShape::Path {
                spacing,
                divide,
                items,
                ..
            },
            P::Divide,
            Flag(on),
        ) => {
            if *divide && !on {
                // Measuring again keeps the distance the items had.
                if let Some(path) = path {
                    *spacing = path.spacing_dividing(*items);
                }
            }
            *divide = on;
        }
        _ => return None,
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;

    use super::*;
    use crate::{Ccs, Entity, EntityId, Point};
    use ArrayProp as P;
    use PropValue::{Angle, Count, Distance, Flag};

    fn grid() -> ArrayShape {
        ArrayShape::Rectangular {
            columns: 3,
            rows: 2,
            column_spacing: 5.0,
            row_spacing: 4.0,
            ccs: Ccs::default(),
        }
    }

    fn ring() -> ArrayShape {
        ArrayShape::polar(Point::new(0.0, 0.0), 4, TAU, true)
    }

    fn along() -> ArrayShape {
        ArrayShape::path(EntityId(7), false, 5, 4.0, true, false)
    }

    fn line() -> Path {
        Path::of(&Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(20.0, 0.0),
        })
        .unwrap()
    }

    #[test]
    fn each_kind_lists_its_own_properties() {
        assert_eq!(props(&grid())[0], P::Columns);
        assert!(props(&ring()).contains(&P::Rotate));
        assert!(props(&along()).contains(&P::Divide));
        for shape in [grid(), ring(), along()] {
            for prop in props(&shape) {
                assert!(value(&shape, *prop, None).is_some(), "{prop:?}");
            }
        }
        assert_eq!(value(&grid(), P::Items, None), None);
    }

    #[test]
    fn a_rectangular_array_takes_counts_and_distances() {
        let s = with(&grid(), P::Columns, Count(6), None).unwrap();
        assert_eq!(value(&s, P::Columns, None), Some(Count(6)));
        let s = with(&s, P::RowSpacing, Distance(-2.5), None).unwrap();
        assert_eq!(value(&s, P::RowSpacing, None), Some(Distance(-2.5)));
        assert_eq!(with(&grid(), P::Columns, Count(0), None), None);
        assert_eq!(
            with(&grid(), P::ColumnSpacing, Distance(f64::NAN), None),
            None
        );
        assert_eq!(with(&grid(), P::Items, Count(2), None), None);
        assert_eq!(with(&grid(), P::Columns, Flag(true), None), None);
    }

    #[test]
    fn the_angle_between_polar_items_sets_the_fill_and_a_full_circle_stays_whole() {
        let s = with(&ring(), P::Between, Angle(FRAC_PI_2 / 2.0), None).unwrap();
        // Four items 45 degrees apart: 135 degrees filled.
        assert_eq!(value(&s, P::Fill, None), Some(Angle(3.0 * FRAC_PI_2 / 2.0)));
        let whole = with(&s, P::Between, Angle(FRAC_PI_2), None).unwrap();
        assert_eq!(value(&whole, P::Fill, None), Some(Angle(TAU)));
        // More than once round is refused.
        assert_eq!(with(&ring(), P::Between, Angle(3.0), None), None);
        assert_eq!(with(&ring(), P::Between, Angle(0.0), None), None);
    }

    #[test]
    fn the_fill_angle_of_a_polar_array_is_held_to_one_turn() {
        let s = with(&ring(), P::Fill, Angle(-FRAC_PI_2), None).unwrap();
        assert_eq!(value(&s, P::Between, None), Some(Angle(-FRAC_PI_2 / 3.0)));
        assert_eq!(with(&ring(), P::Fill, Angle(7.0), None), None);
        let s = with(&ring(), P::Rotate, Flag(false), None).unwrap();
        assert_eq!(value(&s, P::Rotate, None), Some(Flag(false)));
    }

    #[test]
    fn fill_entire_path_is_a_switch_and_shows_the_count_that_fits() {
        let line = line();
        let on = with(&along(), P::FillPath, Flag(true), Some(&line)).unwrap();
        assert_eq!(value(&on, P::FillPath, None), Some(Flag(true)));
        let ArrayShape::Path { spacing, .. } = on else {
            panic!()
        };
        let fit = line.items_fitting(spacing);
        assert_eq!(value(&on, P::Items, Some(&line)), Some(Count(fit)));
        let off = with(&on, P::FillPath, Flag(false), None).unwrap();
        assert_eq!(value(&off, P::FillPath, None), Some(Flag(false)));
    }

    #[test]
    fn setting_the_count_of_a_path_array_ends_fill_entire_path() {
        let ArrayShape::Path { .. } = along() else {
            panic!()
        };
        let mut filling = along();
        if let ArrayShape::Path { fill_path, .. } = &mut filling {
            *fill_path = true;
        }
        let s = with(&filling, P::Items, Count(3), None).unwrap();
        let ArrayShape::Path {
            fill_path, items, ..
        } = s
        else {
            panic!()
        };
        assert_eq!((fill_path, items), (false, 3));
    }

    #[test]
    fn dividing_and_measuring_a_path_array_keep_the_distance_the_items_have() {
        let divided = with(&along(), P::Divide, Flag(true), Some(&line())).unwrap();
        // Five items over 20: 5 apart.
        assert_eq!(
            value(&divided, P::Between, Some(&line())),
            Some(Distance(5.0))
        );
        let measured = with(&divided, P::Divide, Flag(false), Some(&line())).unwrap();
        assert_eq!(value(&measured, P::Between, None), Some(Distance(5.0)));
        // Setting the distance of a divided array measures it.
        let again = with(&divided, P::Between, Distance(2.0), Some(&line())).unwrap();
        assert_eq!(value(&again, P::Divide, None), Some(Flag(false)));
        assert_eq!(with(&along(), P::Between, Distance(0.0), None), None);
    }
}
