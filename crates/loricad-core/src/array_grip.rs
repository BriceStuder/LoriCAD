//! The grips of an associative array, and what dragging one does to its
//! shape. Pure geometry over [`ArrayShape`]: the canvas draws and picks the
//! grips, a command applies the drag and lays the array out again.
//!
//! A rectangular array offers, from the point it is arrayed from (`anchor`,
//! the middle of its sources unless the record says otherwise):
//!
//! - a base grip there, which moves the whole array;
//! - a grip on the last column of the first row, which sets the number of
//!   columns, and one on the last row of the first column, which sets the
//!   number of rows; a grip at the far corner sets both;
//! - a grip on the second column and one on the second row, which set the
//!   distance between columns and between rows. They are shown only when
//!   there are three or more, as AutoCAD shows its spacing grip for polar
//!   arrays: with two, the last item is that one.
//!
//! The counts keep the spacing and follow the pointer to the nearest item.
//! The polar array's grips are in `polar`.

use crate::array::Path;
use crate::array_props::ArrayProp;
use crate::{ArrayShape, Ccs, Point};

mod curve;
mod polar;

/// What dragging an array grip changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrayGripKind {
    /// Moves the array, items and sources together.
    Base,
    /// The number of columns.
    Columns,
    /// The number of rows.
    Rows,
    /// Both numbers, from the far corner.
    Corner,
    /// The distance between columns.
    ColumnSpacing,
    /// The distance between rows.
    RowSpacing,
    /// The centre of a polar array.
    Center,
    /// The number of items of a polar array.
    Items,
    /// The angle between the items of a polar array.
    Angle,
    /// The distance between the items of a path array.
    Spacing,
}

/// One grip of an array.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArrayGrip {
    pub at: Point,
    pub kind: ArrayGripKind,
}

fn grip(at: Point, kind: ArrayGripKind) -> ArrayGrip {
    ArrayGrip { at, kind }
}

/// `anchor` moved by (`x`, `y`) given in the coordinate system of the array.
fn offset(anchor: Point, ccs: Ccs, x: f64, y: f64) -> Point {
    let v = ccs.vector_to_world(Point::new(x, y));
    Point::new(anchor.x + v.x, anchor.y + v.y)
}

/// The grips of an array of this shape arrayed from `anchor`, in a fixed
/// order for its counts: base, columns, rows, corner, then the spacings that
/// are shown; for a polar array, base, centre, items, angle, rows and the row
/// spacing; for a path array, items, spacing, rows and the row spacing (no base grip: its place is its path's).
pub fn grips(shape: &ArrayShape, anchor: Point, path: Option<&Path>) -> Vec<ArrayGrip> {
    if matches!(shape, ArrayShape::Path { .. }) {
        return path.map_or_else(Vec::new, |p| curve::grips(shape, anchor, p));
    }
    if matches!(shape, ArrayShape::Polar { .. }) {
        return polar::grips(shape, anchor);
    }
    let ArrayShape::Rectangular {
        columns,
        rows,
        column_spacing,
        row_spacing,
        ccs,
    } = *shape
    else {
        return Vec::new();
    };
    use ArrayGripKind::{Base, ColumnSpacing, Columns, Corner, RowSpacing, Rows};
    // With one column the grip is where a second would be.
    let across = columns.saturating_sub(1).max(1) as f64 * column_spacing;
    let up = rows.saturating_sub(1).max(1) as f64 * row_spacing;
    let mut all = vec![
        grip(anchor, Base),
        grip(offset(anchor, ccs, across, 0.0), Columns),
        grip(offset(anchor, ccs, 0.0, up), Rows),
        grip(offset(anchor, ccs, across, up), Corner),
    ];
    if columns >= 3 {
        all.push(grip(
            offset(anchor, ccs, column_spacing, 0.0),
            ColumnSpacing,
        ));
    }
    if rows >= 3 {
        all.push(grip(offset(anchor, ccs, 0.0, row_spacing), RowSpacing));
    }
    all
}

/// What a grip's menu offers, as AutoCAD's multifunctional grips do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GripAction {
    /// Drag the grip, as pressing it does.
    Stretch,
    /// Type the value of a property instead.
    Specify(ArrayProp),
}

/// The entries of the menu of a grip of `kind`; the first is what pressing
/// the grip does. A grip with only that one has no menu.
pub fn menu(kind: ArrayGripKind) -> Vec<GripAction> {
    use ArrayGripKind as K;
    use GripAction::{Specify, Stretch};
    let by = |props: &[ArrayProp]| {
        let mut all = vec![Stretch];
        all.extend(props.iter().map(|p| Specify(*p)));
        all
    };
    match kind {
        K::Base | K::Center => by(&[]),
        K::Columns => by(&[ArrayProp::Columns]),
        K::Rows => by(&[ArrayProp::Rows]),
        K::Corner => by(&[ArrayProp::Columns, ArrayProp::Rows]),
        K::ColumnSpacing => by(&[ArrayProp::ColumnSpacing]),
        K::RowSpacing => by(&[ArrayProp::RowSpacing]),
        K::Items => by(&[ArrayProp::Items]),
        K::Angle | K::Spacing => by(&[ArrayProp::Between]),
    }
}

/// How many items a pointer `distance` along an axis stands at, for items
/// `spacing` apart: the nearest, and at least one. `None` when the spacing or
/// the distance is not a usable number.
fn count_at(distance: f64, spacing: f64) -> Option<usize> {
    let steps = (distance / spacing).round();
    (steps.is_finite() && spacing.abs() > 1e-12).then(|| steps.max(0.0) as usize + 1)
}

/// `shape` with the grip of `kind` dragged to `to`, for an array arrayed from
/// `anchor`. `None` when it changes nothing that can be laid out (the base
/// grip, which moves the array, a shape with no such grip, or a distance that
/// is zero or not a number).
pub fn dragged(
    shape: &ArrayShape,
    anchor: Point,
    kind: ArrayGripKind,
    to: Point,
    path: Option<&Path>,
) -> Option<ArrayShape> {
    if matches!(shape, ArrayShape::Path { .. }) {
        return curve::dragged(shape, anchor, kind, to, path?);
    }
    if matches!(shape, ArrayShape::Polar { .. }) {
        return polar::dragged(shape, anchor, kind, to);
    }
    let ArrayShape::Rectangular {
        columns,
        rows,
        column_spacing,
        row_spacing,
        ccs,
    } = *shape
    else {
        return None;
    };
    let v = ccs.vector_from_world(Point::new(to.x - anchor.x, to.y - anchor.y));
    let spacing = |d: f64| (d.is_finite() && d.abs() > 1e-12).then_some(d);
    let (mut c, mut r, mut cs, mut rs) = (columns, rows, column_spacing, row_spacing);
    match kind {
        ArrayGripKind::Base => return None,
        ArrayGripKind::Columns => c = count_at(v.x, column_spacing)?,
        ArrayGripKind::Rows => r = count_at(v.y, row_spacing)?,
        ArrayGripKind::Corner => {
            c = count_at(v.x, column_spacing)?;
            r = count_at(v.y, row_spacing)?;
        }
        ArrayGripKind::ColumnSpacing => cs = spacing(v.x)?,
        ArrayGripKind::RowSpacing => rs = spacing(v.y)?,
        ArrayGripKind::Center
        | ArrayGripKind::Items
        | ArrayGripKind::Angle
        | ArrayGripKind::Spacing => return None,
    }
    Some(ArrayShape::Rectangular {
        columns: c,
        rows: r,
        column_spacing: cs,
        row_spacing: rs,
        ccs,
    })
}

#[cfg(test)]
mod tests {
    use super::{ArrayGrip, ArrayGripKind, ArrayShape, Ccs, Point};

    fn grips(shape: &ArrayShape, anchor: Point) -> Vec<ArrayGrip> {
        super::grips(shape, anchor, None)
    }

    fn dragged(
        shape: &ArrayShape,
        anchor: Point,
        kind: ArrayGripKind,
        to: Point,
    ) -> Option<ArrayShape> {
        super::dragged(shape, anchor, kind, to, None)
    }

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn grid(columns: usize, rows: usize, ccs: Ccs) -> ArrayShape {
        ArrayShape::Rectangular {
            columns,
            rows,
            column_spacing: 5.0,
            row_spacing: 3.0,
            ccs,
        }
    }

    fn at(all: &[ArrayGrip], kind: ArrayGripKind) -> Option<Point> {
        all.iter().find(|g| g.kind == kind).map(|g| g.at)
    }

    fn near(a: Point, b: Point) -> bool {
        (a.x - b.x).hypot(a.y - b.y) < 1e-9
    }

    #[test]
    fn a_rectangular_array_has_a_base_grip_and_one_at_each_far_end() {
        let all = grips(&grid(4, 2, Ccs::default()), p(1.0, 1.0));
        let kinds: Vec<_> = all.iter().map(|g| g.kind).collect();
        use ArrayGripKind::{Base, ColumnSpacing, Columns, Corner, Rows};
        assert_eq!(kinds, [Base, Columns, Rows, Corner, ColumnSpacing]);
        assert!(near(at(&all, Base).unwrap(), p(1.0, 1.0)));
        assert!(near(at(&all, Columns).unwrap(), p(16.0, 1.0)));
        assert!(near(at(&all, Rows).unwrap(), p(1.0, 4.0)));
        assert!(near(at(&all, Corner).unwrap(), p(16.0, 4.0)));
        assert!(near(at(&all, ColumnSpacing).unwrap(), p(6.0, 1.0)));
    }

    #[test]
    fn a_single_column_or_row_has_its_grip_where_a_second_would_be() {
        let all = grips(&grid(1, 1, Ccs::default()), p(0.0, 0.0));
        assert!(near(at(&all, ArrayGripKind::Columns).unwrap(), p(5.0, 0.0)));
        assert!(near(at(&all, ArrayGripKind::Rows).unwrap(), p(0.0, 3.0)));
        assert_eq!(all.len(), 4, "no spacing grips");
    }

    #[test]
    fn the_grips_follow_the_axes_of_the_coordinate_system() {
        let ccs = Ccs::new(p(0.0, 0.0), std::f64::consts::FRAC_PI_2);
        let all = grips(&grid(3, 2, ccs), p(0.0, 0.0));
        // Columns now run up the page and rows to the left.
        assert!(near(
            at(&all, ArrayGripKind::Columns).unwrap(),
            p(0.0, 10.0)
        ));
        assert!(near(at(&all, ArrayGripKind::Rows).unwrap(), p(-3.0, 0.0)));
    }

    #[test]
    fn dragging_a_count_grip_sets_the_count_to_the_nearest_item() {
        let shape = grid(4, 2, Ccs::default());
        let columns = dragged(&shape, p(0.0, 0.0), ArrayGripKind::Columns, p(22.0, 9.0));
        // 22 / 5 rounds to 4 steps: 5 columns. The height is ignored.
        assert_eq!(columns, Some(grid(5, 2, Ccs::default())));
        let rows = dragged(&shape, p(0.0, 0.0), ArrayGripKind::Rows, p(1.0, 6.5));
        assert_eq!(rows, Some(grid(4, 3, Ccs::default())));
        let corner = dragged(&shape, p(0.0, 0.0), ArrayGripKind::Corner, p(10.0, 6.0));
        assert_eq!(corner, Some(grid(3, 3, Ccs::default())));
    }

    #[test]
    fn a_count_never_drops_below_one() {
        let shape = grid(4, 2, Ccs::default());
        let back = dragged(&shape, p(0.0, 0.0), ArrayGripKind::Columns, p(-30.0, 0.0));
        assert_eq!(back, Some(grid(1, 2, Ccs::default())));
    }

    #[test]
    fn dragging_a_spacing_grip_sets_the_distance_and_keeps_the_counts() {
        let shape = grid(4, 4, Ccs::default());
        let wider = dragged(
            &shape,
            p(0.0, 0.0),
            ArrayGripKind::ColumnSpacing,
            p(7.5, 2.0),
        );
        let Some(ArrayShape::Rectangular {
            columns,
            column_spacing,
            row_spacing,
            ..
        }) = wider
        else {
            panic!("a rectangular shape");
        };
        assert_eq!((columns, column_spacing, row_spacing), (4, 7.5, 3.0));
        // At the anchor the distance is nothing: refused.
        let none = dragged(&shape, p(0.0, 0.0), ArrayGripKind::RowSpacing, p(4.0, 0.0));
        assert_eq!(none, None);
    }

    #[test]
    fn the_base_grip_and_other_shapes_have_nothing_to_lay_out() {
        let shape = grid(3, 3, Ccs::default());
        assert_eq!(
            dragged(&shape, p(0.0, 0.0), ArrayGripKind::Base, p(1.0, 1.0)),
            None
        );
        let path = ArrayShape::path(crate::EntityId(1), false, 4, 2.0, true, false);
        assert!(grips(&path, p(0.0, 0.0)).is_empty());
        assert_eq!(
            dragged(&path, p(0.0, 0.0), ArrayGripKind::Columns, p(1.0, 1.0)),
            None
        );
    }

    #[test]
    fn a_grip_menu_starts_with_the_drag_and_offers_the_values_it_sets() {
        use super::{
            menu,
            GripAction::{Specify, Stretch},
        };
        use crate::array_props::ArrayProp as P;
        assert_eq!(menu(ArrayGripKind::Base), [Stretch]);
        assert_eq!(menu(ArrayGripKind::Columns), [Stretch, Specify(P::Columns)]);
        assert_eq!(
            menu(ArrayGripKind::Corner),
            [Stretch, Specify(P::Columns), Specify(P::Rows)]
        );
        assert_eq!(menu(ArrayGripKind::Angle), [Stretch, Specify(P::Between)]);
        assert_eq!(menu(ArrayGripKind::Spacing), [Stretch, Specify(P::Between)]);
    }

    #[test]
    fn a_drag_that_is_not_a_number_changes_nothing() {
        let shape = grid(3, 3, Ccs::default());
        let bad = p(f64::NAN, 0.0);
        assert_eq!(
            dragged(&shape, p(0.0, 0.0), ArrayGripKind::Columns, bad),
            None
        );
    }
}
