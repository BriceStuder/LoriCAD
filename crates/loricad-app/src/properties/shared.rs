//! What several selected entities have in common: the name the panel gives
//! them, the rows they share and a shared value.

use loricad_core::{Entity, EntityKind};
use loricad_ui::key;

use super::{oblong, polyline, rows, value, Field, Row};

/// The name the panel gives the given entities of `kind`: "Rectangular
/// polyline" when every polyline among them traces a rectangle, "Oblong
/// polyline" when every one traces an oblong.
pub fn title(kind: EntityKind, entities: &[&Entity]) -> &'static str {
    let every = |is: fn(&Entity) -> bool| {
        kind == EntityKind::Polyline && entities.iter().filter(|e| e.kind() == kind).all(|e| is(e))
    };
    if every(|e| polyline::rectangle(e).is_some()) {
        key!("Rectangular polyline")
    } else if every(|e| oblong::slot(e).is_some()) {
        key!("Oblong polyline")
    } else {
        kind.title()
    }
}

/// Rows that every given entity has (same field and label), in the first
/// entity's order. Entities of different kinds currently share little, since
/// layer, colour and so on do not exist yet.
pub fn common_rows(entities: &[&Entity]) -> Vec<Row> {
    let Some((first, rest)) = entities.split_first() else {
        return Vec::new();
    };
    rows(first)
        .iter()
        .filter(|r| {
            rest.iter().all(|e| {
                rows(e)
                    .iter()
                    .any(|o| o.field == r.field && o.label == r.label)
            })
        })
        .copied()
        .collect()
}

/// The value a field has on every one of several objects, or `None` when they
/// differ (or there are none).
pub(super) fn shared_value(mut values: impl Iterator<Item = f64>) -> Option<f64> {
    let first = values.next()?;
    // A value that is not a number is shared with nothing, itself included.
    (first.is_finite() && values.all(|v| (v - first).abs() < 1e-9)).then_some(first)
}

/// The label of the row that adds up `field` across several entities, shown
/// under that field's own row: lengths and areas.
pub fn total_label(field: Field) -> Option<&'static str> {
    match field {
        Field::Length => Some(key!("Total length")),
        Field::Area => Some(key!("Total area")),
        _ => None,
    }
}

/// `field` added up across several entities; not a number when one of them
/// cannot be measured.
pub fn total(entities: &[&Entity], field: Field) -> f64 {
    entities.iter().map(|e| value(e, field)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::Point;

    #[test]
    fn totals_add_up_lengths_and_areas() {
        let line = Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(3.0, 4.0),
        };
        let quarter = Entity::Arc {
            center: Point::new(0.0, 0.0),
            radius: 2.0,
            start: 0.0,
            end: std::f64::consts::FRAC_PI_2,
        };
        let sum = total(&[&line, &line, &quarter], Field::Length);
        assert!((sum - (10.0 + std::f64::consts::PI)).abs() < 1e-9);
        assert_eq!(total(&[], Field::Length), 0.0);
        let square = Entity::Rectangle {
            min: Point::new(0.0, 0.0),
            max: Point::new(2.0, 3.0),
        };
        assert_eq!(total(&[&square, &square], Field::Length), 20.0);
        assert_eq!(total(&[&square, &square], Field::Area), 12.0);
        assert_eq!(total_label(Field::Area), Some("Total area"));
        assert_eq!(total_label(Field::Radius), None);
    }
}
