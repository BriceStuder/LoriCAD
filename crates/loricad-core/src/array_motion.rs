//! Carrying an array's record along when all its objects are moved, turned,
//! scaled or mirrored, so that laying the array out again afterwards (the
//! Array tab, a grip, ARRAYEDIT) gives what is on the screen: the point it is
//! arrayed from, a polar array's centre, a rectangular array's axes and the
//! distances all follow.
//!
//! A path array's path is an object of its own and stays where it is, unless
//! it is transformed with the rest. What was done to single items
//! (`ArrayRecord::overrides`) is not carried: nothing makes one yet.

use crate::{ArrayRecord, ArrayShape, Ccs, Point};

/// A change made to every object of an array.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    Move {
        dx: f64,
        dy: f64,
    },
    Rotate {
        about: Point,
        angle: f64,
    },
    /// A positive `factor`.
    Scale {
        about: Point,
        factor: f64,
    },
    /// Reflection in the line through `a` and `b`.
    Mirror {
        a: Point,
        b: Point,
    },
}

impl Motion {
    fn point(self, p: Point) -> Point {
        match self {
            Motion::Move { dx, dy } => p.translated(dx, dy),
            Motion::Rotate { about, angle } => p.rotated(about, angle),
            Motion::Scale { about, factor } => p.scaled(about, factor),
            Motion::Mirror { a, b } => p.mirrored(a, b),
        }
    }

    /// What lengths are multiplied by.
    fn factor(self) -> f64 {
        match self {
            Motion::Scale { factor, .. } => factor,
            _ => 1.0,
        }
    }

    /// Whether it turns the drawing over, so a turn the right way becomes
    /// one the other way.
    fn flips(self) -> bool {
        matches!(self, Motion::Mirror { .. })
    }

    /// The direction `angle` points in afterwards.
    fn direction(self, angle: f64) -> f64 {
        match self {
            Motion::Rotate { angle: by, .. } => angle + by,
            Motion::Mirror { a, b } => 2.0 * (b.y - a.y).atan2(b.x - a.x) - angle,
            _ => angle,
        }
    }
}

impl ArrayRecord {
    /// The record of the array after `motion` was made to all its objects.
    pub fn carried(&self, motion: Motion) -> ArrayRecord {
        let k = motion.factor();
        // Rows are laid to the left of their line (a path's, or a polar
        // array's way out), which turning over puts on the right.
        let row = |d: f64| if motion.flips() { -d * k } else { d * k };
        let shape = match self.shape {
            ArrayShape::Rectangular {
                columns,
                rows,
                column_spacing,
                row_spacing,
                ccs,
            } => ArrayShape::Rectangular {
                columns,
                rows,
                column_spacing: column_spacing * k,
                row_spacing: row(row_spacing),
                ccs: Ccs::new(motion.point(ccs.origin), motion.direction(ccs.angle)),
            },
            ArrayShape::Polar {
                center,
                items,
                fill,
                rotate,
                rows,
                row_spacing,
            } => ArrayShape::Polar {
                center: motion.point(center),
                items,
                fill: if motion.flips() { -fill } else { fill },
                rotate,
                rows,
                row_spacing: row_spacing * k,
            },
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
                tangent,
            } => ArrayShape::Path {
                path,
                reversed,
                items,
                spacing: spacing * k,
                align,
                divide,
                fill_path,
                rows,
                row_spacing: row(row_spacing),
                tangent: tangent.map(|t| motion.direction(t)),
            },
        };
        ArrayRecord {
            shape,
            base: self.base.map(|b| motion.point(b)),
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::array_layout::layout;
    use crate::EntityId;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn record(shape: ArrayShape) -> ArrayRecord {
        ArrayRecord {
            id: 1,
            sources: vec![EntityId(1)],
            items: Vec::new(),
            shape,
            base: Some(p(1.0, 1.0)),
            overrides: Vec::new(),
        }
    }

    fn grid() -> ArrayShape {
        ArrayShape::Rectangular {
            columns: 3,
            rows: 2,
            column_spacing: 5.0,
            row_spacing: 4.0,
            ccs: Ccs::default(),
        }
    }

    /// Two points of the objects, as each item of the array laid out from
    /// `record` has them, with the objects themselves where they are.
    fn places(record: &ArrayRecord, probes: [Point; 2]) -> Vec<Point> {
        let base = record.base.unwrap();
        let items = layout(&record.shape, base, None).unwrap();
        let each = |i: &crate::array::Placement| probes.map(|q| i.apply_point(q));
        items.iter().flat_map(each).collect()
    }

    fn same(a: &[Point], b: &[Point]) {
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b) {
            assert!((x.x - y.x).hypot(x.y - y.y) < 1e-9, "{a:?} is not {b:?}");
        }
    }

    /// What laying the carried record out from the moved objects gives is
    /// what the old items become, point for point (so each item keeps the
    /// way it faces as well as where it is).
    fn agrees(shape: ArrayShape, motion: Motion) {
        let old = record(shape);
        let probes = [p(1.0, 1.0), p(2.5, 1.5)];
        let moved: Vec<Point> = places(&old, probes)
            .into_iter()
            .map(|q| motion.point(q))
            .collect();
        let new = old.carried(motion);
        assert_eq!(new.base, Some(motion.point(old.base.unwrap())));
        same(&places(&new, probes.map(|q| motion.point(q))), &moved);
    }

    #[test]
    fn a_rectangular_record_follows_every_kind_of_motion() {
        agrees(grid(), Motion::Move { dx: 3.0, dy: -2.0 });
        agrees(
            grid(),
            Motion::Rotate {
                about: p(2.0, 1.0),
                angle: 0.7,
            },
        );
        agrees(
            grid(),
            Motion::Scale {
                about: p(0.0, 3.0),
                factor: 2.5,
            },
        );
        agrees(
            grid(),
            Motion::Mirror {
                a: p(0.0, 0.0),
                b: p(1.0, 2.0),
            },
        );
    }

    #[test]
    fn a_polar_record_follows_every_kind_of_motion() {
        let ring = ArrayShape::polar(p(6.0, 1.0), 5, 2.0, false);
        agrees(ring, Motion::Move { dx: 3.0, dy: -2.0 });
        agrees(
            ring,
            Motion::Rotate {
                about: p(2.0, 1.0),
                angle: 0.7,
            },
        );
        agrees(
            ring,
            Motion::Scale {
                about: p(0.0, 3.0),
                factor: 0.5,
            },
        );
        agrees(
            ring,
            Motion::Mirror {
                a: p(0.0, 0.0),
                b: p(1.0, 2.0),
            },
        );
    }

    #[test]
    fn a_polar_record_whose_items_turn_follows_too() {
        let ring = ArrayShape::polar(p(6.0, 1.0), 5, 2.0, true);
        let about = p(2.0, 1.0);
        agrees(ring, Motion::Rotate { about, angle: 0.7 });
        agrees(ring, Motion::Scale { about, factor: 0.5 });
        agrees(
            ring,
            Motion::Mirror {
                a: p(0.0, 0.0),
                b: p(1.0, 2.0),
            },
        );
    }

    #[test]
    fn mirroring_turns_a_rectangular_arrays_axes_over() {
        let old = record(grid());
        let line = Motion::Mirror {
            a: p(0.0, 0.0),
            b: p(1.0, 0.0),
        };
        let ArrayShape::Rectangular {
            row_spacing, ccs, ..
        } = old.carried(line).shape
        else {
            panic!("rectangular");
        };
        // Columns still run east; rows that went up now go down.
        assert_eq!((row_spacing, ccs.angle), (-4.0, 0.0));
    }

    #[test]
    fn scaling_changes_the_distances_and_turning_does_not() {
        let scale = Motion::Scale {
            about: p(0.0, 0.0),
            factor: 3.0,
        };
        let ArrayShape::Rectangular {
            column_spacing,
            row_spacing,
            ..
        } = record(grid()).carried(scale).shape
        else {
            panic!("rectangular");
        };
        assert_eq!((column_spacing, row_spacing), (15.0, 12.0));
        let turn = Motion::Rotate {
            about: p(0.0, 0.0),
            angle: 1.0,
        };
        let ArrayShape::Rectangular { column_spacing, .. } = record(grid()).carried(turn).shape
        else {
            panic!("rectangular");
        };
        assert_eq!(column_spacing, 5.0);
    }

    #[test]
    fn a_path_record_keeps_its_path_and_scales_its_distances() {
        let path = ArrayShape::path(EntityId(9), true, 4, 2.0, true, false);
        let carried = record(path).carried(Motion::Scale {
            about: p(0.0, 0.0),
            factor: 2.0,
        });
        let ArrayShape::Path {
            path,
            reversed,
            spacing,
            ..
        } = carried.shape
        else {
            panic!("path");
        };
        assert_eq!((path, reversed, spacing), (EntityId(9), true, 4.0));
    }

    #[test]
    fn the_direction_objects_point_in_turns_and_flips_with_them() {
        let path =
            ArrayShape::path(EntityId(9), false, 4, 2.0, true, false).with_tangent(Some(0.5));
        let tangent = |motion| match record(path).carried(motion).shape {
            ArrayShape::Path { tangent, .. } => tangent,
            _ => None,
        };
        let turned = Motion::Rotate {
            about: p(3.0, 3.0),
            angle: 0.25,
        };
        assert!((tangent(turned).unwrap() - 0.75).abs() < 1e-12);
        let flipped = Motion::Mirror {
            a: p(0.0, 0.0),
            b: p(1.0, 0.0),
        };
        assert!((tangent(flipped).unwrap() + 0.5).abs() < 1e-12);
        assert_eq!(tangent(Motion::Move { dx: 1.0, dy: 2.0 }), Some(0.5));
    }
}
