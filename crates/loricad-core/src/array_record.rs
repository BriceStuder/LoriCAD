//! Associative arrays: what the drawing remembers of an array so that it can
//! be edited as a whole.
//!
//! The items of an array are ordinary objects. The drawing keeps a record
//! beside them: which objects were arrayed (the sources), which objects are the
//! copies made (the items), and the settings the copies were laid out with.
//! ARRAYEDIT changes the settings and lays the copies out again. Erasing an
//! item or a source does not end the record: an item that is gone is simply not
//! there to replace.

use crate::array::Placement;
use crate::{Ccs, EntityId, Point};

/// How the items of an array are laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ArrayShape {
    /// Rows and columns along the axes of the coordinate system it was made in.
    Rectangular {
        columns: usize,
        rows: usize,
        column_spacing: f64,
        row_spacing: f64,
        ccs: Ccs,
    },
    /// Round a centre, `fill` radians in all (negative is clockwise). With
    /// `rows` above 1 there are rings, each `row_spacing` further out.
    Polar {
        center: Point,
        items: usize,
        fill: f64,
        rotate: bool,
        rows: usize,
        row_spacing: f64,
    },
    /// Along a path curve (the object `path`, run from its end when
    /// `reversed`), spaced `spacing` apart, or spread over it when `divide`.
    /// With `fill_path` (and not `divide`) the count follows the path's
    /// length. With `rows` above 1 there are lines of items beside the first,
    /// each `row_spacing` further to its left.
    Path {
        path: EntityId,
        reversed: bool,
        items: usize,
        spacing: f64,
        align: bool,
        divide: bool,
        fill_path: bool,
        rows: usize,
        row_spacing: f64,
        /// The direction the objects point in, as an angle, which is made
        /// tangent to the path (the "2 Points" tangent direction); `None`
        /// when they point along the path where it starts.
        tangent: Option<f64>,
    },
}

impl ArrayShape {
    /// A polar array of one ring.
    pub fn polar(center: Point, items: usize, fill: f64, rotate: bool) -> ArrayShape {
        ArrayShape::Polar {
            center,
            items,
            fill,
            rotate,
            rows: 1,
            row_spacing: 0.0,
        }
    }

    /// A path array of one line of items, its count as given.
    pub fn path(
        path: EntityId,
        reversed: bool,
        items: usize,
        spacing: f64,
        align: bool,
        divide: bool,
    ) -> ArrayShape {
        ArrayShape::Path {
            path,
            reversed,
            items,
            spacing,
            align,
            divide,
            fill_path: false,
            rows: 1,
            row_spacing: 0.0,
            tangent: None,
        }
    }

    /// A path array with its objects pointing in the direction `tangent`
    /// (an angle) to be tangent to the path; the shape of another kind is
    /// as it was.
    pub fn with_tangent(self, to: Option<f64>) -> ArrayShape {
        match self {
            ArrayShape::Path {
                path,
                reversed,
                items,
                spacing,
                align,
                divide,
                fill_path,
                rows,
                row_spacing,
                ..
            } => ArrayShape::Path {
                path,
                reversed,
                items,
                spacing,
                align,
                divide,
                fill_path,
                rows,
                row_spacing,
                tangent: to,
            },
            other => other,
        }
    }

    /// A path array that fills its path or not; the shape of another kind is
    /// as it was.
    pub fn with_fill_path(mut self, filling: bool) -> ArrayShape {
        if let ArrayShape::Path { fill_path, .. } = &mut self {
            *fill_path = filling;
        }
        self
    }

    /// This shape with what a command does not ask about (rows, and whether
    /// a path array fills its path) taken from `old`, when it is of the same
    /// kind.
    pub fn keeping_extras_of(self, old: &ArrayShape) -> ArrayShape {
        match (self, old) {
            (
                ArrayShape::Polar {
                    center,
                    items,
                    fill,
                    rotate,
                    ..
                },
                ArrayShape::Polar {
                    rows, row_spacing, ..
                },
            ) => ArrayShape::Polar {
                center,
                items,
                fill,
                rotate,
                rows: *rows,
                row_spacing: *row_spacing,
            },
            (
                ArrayShape::Path {
                    path,
                    reversed,
                    items,
                    spacing,
                    align,
                    divide,
                    ..
                },
                ArrayShape::Path {
                    fill_path,
                    rows,
                    row_spacing,
                    tangent,
                    ..
                },
            ) => ArrayShape::Path {
                path,
                reversed,
                items,
                spacing,
                align,
                divide,
                fill_path: *fill_path,
                rows: *rows,
                row_spacing: *row_spacing,
                tangent: *tangent,
            },
            (shape, _) => shape,
        }
    }
}

/// What was done to one item of an array by hand, kept so that laying the
/// array out again leaves it as it was left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ItemChange {
    /// The item was erased.
    Erased,
    /// The item sits here instead of where the layout puts it.
    Placed(Placement),
}

/// An [`ItemChange`] and the item it is to: its place in the layout, counting
/// the objects themselves as 0 (which overrides leave alone).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemOverride {
    pub index: usize,
    pub change: ItemChange,
}

/// One array of the drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct ArrayRecord {
    /// Names the array within the drawing.
    pub id: u64,
    /// The objects arrayed, which are the first item.
    pub sources: Vec<EntityId>,
    /// The copies made, in the order they were laid out.
    pub items: Vec<EntityId>,
    pub shape: ArrayShape,
    /// The point the objects are arrayed from (the centre of a polar array's
    /// first item): `None` is the middle of the sources.
    pub base: Option<Point>,
    /// What was done to single items, by index, lowest first.
    pub overrides: Vec<ItemOverride>,
}

impl ArrayRecord {
    /// Whether the object is a source or an item of this array.
    pub fn holds(&self, id: EntityId) -> bool {
        self.sources.contains(&id) || self.items.contains(&id)
    }

    /// The record of the array moved by (`dx`, `dy`) with its objects: the
    /// point it is arrayed from and a polar array's centre go with them. A
    /// path array's path is an object of its own and stays where it is.
    pub fn moved(&self, dx: f64, dy: f64) -> ArrayRecord {
        self.carried(crate::array_motion::Motion::Move { dx, dy })
    }

    /// The kind of array, as the command that makes it is called.
    pub fn kind(&self) -> &'static str {
        match self.shape {
            ArrayShape::Rectangular { .. } => "Rectangular",
            ArrayShape::Polar { .. } => "Polar",
            ArrayShape::Path { .. } => "Path",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_record_takes_its_base_and_a_polar_centre_along() {
        let record = |shape| ArrayRecord {
            id: 1,
            sources: vec![EntityId(1)],
            items: Vec::new(),
            shape,
            base: Some(Point::new(1.0, 1.0)),
            overrides: Vec::new(),
        };
        let polar = record(ArrayShape::polar(Point::new(5.0, 0.0), 6, 6.0, true));
        let moved = polar.moved(2.0, 3.0);
        assert_eq!(moved.base, Some(Point::new(3.0, 4.0)));
        assert!(matches!(
            moved.shape,
            ArrayShape::Polar { center, .. } if center == Point::new(7.0, 3.0)
        ));
        // Nothing else changes, and a record with no base keeps none.
        assert_eq!(moved.sources, polar.sources);
        let none = ArrayRecord {
            base: None,
            ..polar
        };
        assert_eq!(none.moved(1.0, 1.0).base, None);
    }
}
