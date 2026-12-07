//! The Properties rows of a table: where it sits, how many rows and columns it
//! has and its overall size (all read only), and the text height typing sets.
//! Cell text and the row and column sizes are edited by `TABLEDIT` and grips.

use loricad_core::{arc, Entity, Point, Table};
use loricad_ui::key;

use super::{row, Field, Row, Unit};

pub(super) const ROWS: &[Row] = &[
    row(Field::X1, key!("Position X"), Unit::Length, true),
    row(Field::Y1, key!("Position Y"), Unit::Length, true),
    row(Field::Angle, key!("Rotation"), Unit::Angle, true),
    row(Field::Rows, key!("Rows"), Unit::Count, false),
    row(Field::Columns, key!("Columns"), Unit::Count, false),
    row(Field::RectWidth, key!("Width"), Unit::Length, false),
    row(Field::Height, key!("Height"), Unit::Length, false),
    row(Field::TextHeight, key!("Text height"), Unit::Length, true),
];

pub(super) fn value(t: &Table, field: Field) -> f64 {
    match field {
        Field::X1 => t.origin.x,
        Field::Y1 => t.origin.y,
        Field::Angle => t.rotation.to_degrees(),
        Field::Rows => t.rows.len() as f64,
        Field::Columns => t.columns.len() as f64,
        Field::RectWidth => t.width(),
        Field::Height => t.height(),
        Field::TextHeight => t.text_height,
        _ => f64::NAN,
    }
}

/// The table with `field` set to `new`, or `None` for a derived or invalid one.
pub(super) fn with_value(t: &Table, field: Field, new: f64) -> Option<Entity> {
    let mut out = t.clone();
    match field {
        Field::X1 => out.origin = Point::new(new, t.origin.y),
        Field::Y1 => out.origin = Point::new(t.origin.x, new),
        Field::Angle => out.rotation = arc::normalize(new.to_radians()),
        Field::TextHeight if new > 0.0 => out.text_height = new,
        _ => return None,
    }
    out.validate().ok()?;
    Some(Entity::Table(Box::new(out)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::TextStyleId;

    fn table() -> Table {
        let mut t = Table::new(Point::new(1.0, 2.0), 3, 2, 5.0, 10.0, 2.5, TextStyleId(0));
        t.columns[1] = 20.0;
        t
    }

    #[test]
    fn it_shows_its_counts_and_size_and_edits_its_place_and_text_height() {
        let t = table();
        assert_eq!(value(&t, Field::Rows), 3.0);
        assert_eq!(value(&t, Field::Columns), 2.0);
        assert_eq!(value(&t, Field::RectWidth), 30.0);
        assert_eq!(value(&t, Field::Height), 15.0);
        let Some(Entity::Table(moved)) = with_value(&t, Field::X1, 7.0) else {
            panic!("moved");
        };
        assert_eq!(moved.origin, Point::new(7.0, 2.0));
        let Some(Entity::Table(turned)) = with_value(&t, Field::Angle, 90.0) else {
            panic!("turned");
        };
        assert!((turned.rotation - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!(with_value(&t, Field::TextHeight, 4.0).is_some());
        assert!(with_value(&t, Field::TextHeight, -1.0).is_none());
        assert!(with_value(&t, Field::Rows, 9.0).is_none());
    }
}
