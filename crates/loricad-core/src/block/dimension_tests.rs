//! Dimensions inside blocks.

use std::sync::Arc;

use super::tests::square_block;
use super::Insert;
use crate::{DimStyle, Dimension, Entity, Point};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A block's dimension at half size: smaller words that still say what the
/// block measures, as AutoCAD draws it.
#[test]
fn a_scaled_insert_scales_its_dimensions_words_and_all() {
    let d = Dimension::aligned(
        p(0.0, 0.0),
        p(100.0, 0.0),
        p(0.0, 20.0),
        &DimStyle::default(),
    );
    let mut block = (*square_block()).clone();
    block.base = p(0.0, 0.0);
    block.entities.truncate(1);
    block.entities[0].entity = Entity::Dimension(Box::new(d));
    let block = Arc::new(block);
    let words = |scale: f64| {
        let mut insert = Insert::new(block.clone(), p(10.0, 0.0));
        (insert.scale_x, insert.scale_y) = (scale, scale);
        let whole = insert.bounds();
        // At its own size a dimension stays one object.
        let text = insert
            .picture()
            .into_iter()
            .flat_map(|e| match e {
                Entity::Dimension(d) => d.picture(),
                other => vec![other],
            })
            .find_map(|e| match e {
                Entity::MText(t) => Some((t.nominal_height, t.contents.clone())),
                _ => None,
            });
        (text.expect("words"), whole)
    };
    let ((full, said), big) = words(1.0);
    let ((half, still), small) = words(0.5);
    assert_eq!(half, full / 2.0);
    assert_eq!(still, said);
    assert!(((big.max.x - big.min.x) - 2.0 * (small.max.x - small.min.x)).abs() < 1e-9);
    assert!((small.max.y - big.max.y / 2.0).abs() < 1e-9);
}
