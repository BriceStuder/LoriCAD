//! Annotations given the scale of the zone they lie in.

use super::*;
use crate::{
    mleader::MLeaderStyle, DimStyle, Dimension, LayerId, Leader, MLeader, MText, Point,
    SingleLineText, TextAlignment, TextAlignmentMode, TextStyleId, Viewport, ViewportId,
};
use UnscaledSize::{Drawing, Paper};

const STANDARD: TextStyleId = TextStyleId::STANDARD;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A plan at 1:50, 20000 wide, with a detail at 1:20, 1000 wide round
/// (5000, 0), in it.
fn plan() -> (Document, Vec<ViewportId>) {
    let mut doc = Document::default();
    let (layout, first) = doc.add_new_layout("Plan", 594.0, 420.0);
    doc.remove(first);
    let windows = [(p(0.0, 0.0), 400.0, 0.02), (p(5000.0, 0.0), 50.0, 0.05)];
    let ids = (windows.into_iter())
        .map(|(at, size, scale)| {
            let mut vp = Viewport::framing(p(200.0, 200.0), size, size, None);
            (vp.view_center, vp.scale) = (at, scale);
            doc.push_viewport(layout, vp)
        })
        .collect();
    doc.set_active_layout(None);
    (doc, ids)
}

fn add(doc: &mut Document, entity: Entity, unit: Option<f64>) -> EntityId {
    let id = doc.allocate_id();
    let attrs = Attributes {
        annotation_scale: unit,
        ..Attributes::on_layer(LayerId::DEFAULT)
    };
    doc.push(Object::new(id, entity, attrs, None));
    id
}

fn text(at: Point, height: f64) -> Entity {
    Entity::Text(Box::new(SingleLineText::new(at, height, "A", STANDARD)))
}

/// A dimension begun at `at` whose style has the overall scale `scale`.
fn dimension(at: Point, scale: f64) -> Entity {
    let style = DimStyle {
        scale,
        ..DimStyle::default()
    };
    let (b, line) = (p(at.x + 100.0, at.y), p(at.x, at.y + 50.0));
    Entity::Dimension(Box::new(Dimension::linear(at, b, line, 0.0, &style)))
}

fn size(fitted: &Fitted) -> Option<f64> {
    fitted.entity.as_ref().map(|entity| match entity {
        Entity::Text(t) => t.placement.height,
        Entity::MText(t) => t.nominal_height,
        Entity::Dimension(d) => d.style.scale,
        Entity::Leader(l) => l.arrow_size,
        Entity::MLeader(m) => m.look.arrow_size,
        other => panic!("no annotation: {other:?}"),
    })
}

/// The id, new size and new scale of each.
fn sizes(fitting: &ZoneFitting) -> Vec<(EntityId, Option<f64>, Option<f64>)> {
    (fitting.fitted.iter())
        .map(|f| (f.id, size(f), f.attrs.annotation_scale))
        .collect()
}

#[test]
fn each_annotation_takes_the_scale_of_the_zone_it_is_in() {
    let (mut doc, _) = plan();
    let into_detail = add(&mut doc, text(p(5000.0, 0.0), 125.0), Some(50.0));
    let out_of_it = add(&mut doc, text(p(0.0, 0.0), 50.0), Some(20.0));
    // 3.5 mm by hand stays 3.5 mm.
    let by_hand = add(&mut doc, text(p(5000.0, 9.0), 175.0), Some(50.0));
    let dim = add(&mut doc, dimension(p(5000.0, 0.0), 50.0), Some(50.0));
    let right = add(&mut doc, text(p(0.0, 0.0), 125.0), Some(50.0));
    let far = add(&mut doc, text(p(50_000.0, 0.0), 125.0), Some(50.0));
    let line = add(
        &mut doc,
        Entity::Line {
            start: p(0.0, 0.0),
            end: p(1.0, 1.0),
        },
        None,
    );
    let not_chosen = add(&mut doc, text(p(5000.0, 0.0), 125.0), Some(50.0));

    let ids = [into_detail, out_of_it, by_hand, dim, right, far, line];
    let fitting = doc.annotations_fitted(&ids, Drawing);
    assert_eq!(
        sizes(&fitting),
        [
            (into_detail, Some(50.0), Some(20.0)),
            (out_of_it, Some(125.0), Some(50.0)),
            (by_hand, Some(70.0), Some(20.0)),
            (dim, Some(20.0), Some(20.0)),
        ]
    );
    assert!((fitting.fitted[0].scale - 0.05).abs() < 1e-12);
    assert_eq!((fitting.already, fitting.outside), (1, 1));
    assert_eq!((fitting.unscaled, fitting.unsure), (0, false));
    assert_eq!(fitting.count(), 6, "the line is no annotation");
    assert!(!fitting.fitted.iter().any(|f| f.id == not_chosen));

    // A multileader too: its sizes are kept, not its overall scale.
    let style = MLeaderStyle::standard().at_scale(Some(50.0));
    let points = vec![p(5000.0, 0.0), p(5100.0, 50.0)];
    let leader = Entity::MLeader(Box::new(MLeader::build(&style, points, "A").unwrap()));
    let arrow = match &leader {
        Entity::MLeader(m) => m.look.arrow_size,
        _ => 0.0,
    };
    let leader = add(&mut doc, leader, Some(50.0));
    let fitting = doc.annotations_fitted(&[leader], Drawing);
    assert_eq!(sizes(&fitting)[0].1, Some(arrow * 0.4));

    // It asks nothing of the drawing's switch, which is off here.
    assert_ne!(doc.zone_sizing(), Some(true));
}

#[test]
fn a_viewport_worked_through_gives_its_scale_and_a_sheet_none() {
    let (mut doc, vp) = plan();
    let layout = doc.layouts()[0].id;
    let made = add(&mut doc, text(p(5000.0, 0.0), 50.0), Some(20.0));
    doc.set_active_viewport(Some((layout, vp[0])));
    let fitting = doc.annotations_fitted(&[made], Drawing);
    assert_eq!(sizes(&fitting), [(made, Some(125.0), Some(50.0))]);
    doc.set_active_viewport(None);
    doc.set_active_layout(Some(layout));
    assert!(doc.annotations_fitted(&[made], Drawing).fitted.is_empty());
}

#[test]
fn one_that_keeps_no_scale_is_sized_as_the_answer_says() {
    let (mut doc, _) = plan();
    let old = add(&mut doc, text(p(0.0, 0.0), 125.0), None);
    let small = add(&mut doc, text(p(5000.0, 0.0), 2.5), None);
    let ids = [old, small];
    let fitting = doc.annotations_fitted(&ids, Drawing);
    assert_eq!(
        sizes(&fitting),
        [(old, None, Some(50.0)), (small, None, Some(20.0))]
    );
    assert_eq!((fitting.unscaled, fitting.unsure), (2, true));
    let fitting = doc.annotations_fitted(&ids, Paper);
    assert_eq!(
        sizes(&fitting),
        [
            (old, Some(6250.0), Some(50.0)),
            (small, Some(50.0), Some(20.0))
        ]
    );
}

#[test]
fn a_dimension_without_a_scale_is_judged_by_its_overall_one() {
    let (mut doc, _) = plan();
    let right = add(&mut doc, dimension(p(0.0, 0.0), 50.0), None);
    let other = add(&mut doc, dimension(p(0.0, 0.0), 1.0), None);
    // Right in either case: there is nothing to ask.
    for answer in [Drawing, Paper] {
        let fitting = doc.annotations_fitted(&[right], answer);
        assert_eq!(sizes(&fitting), [(right, None, Some(50.0))]);
        assert_eq!((fitting.unscaled, fitting.unsure), (1, false));
    }
    let fitting = doc.annotations_fitted(&[right, other], Drawing);
    assert_eq!((fitting.fitted.len(), fitting.off_scale), (1, 1));
    assert!(fitting.unsure);
    let fitting = doc.annotations_fitted(&[other], Paper);
    assert_eq!(sizes(&fitting), [(other, Some(50.0), Some(50.0))]);
}

#[test]
fn a_locked_layer_and_a_text_between_two_points_are_left_and_counted() {
    let (mut doc, _) = plan();
    let layer = doc.allocate_layer_id();
    let mut locked = doc.layers()[0].clone();
    (locked.id, locked.name, locked.locked) = (layer, "Locked".to_owned(), true);
    doc.push_layer(locked);
    let mut ids = Vec::new();
    for unit in [Some(50.0), None] {
        let id = add(&mut doc, text(p(5000.0, 0.0), 125.0), unit);
        let mut attrs = doc.object(id).unwrap().attrs.clone();
        attrs.layer = layer;
        doc.replace_attrs(id, attrs);
        ids.push(id);
    }
    let mut aligned = SingleLineText::new(p(5000.0, 0.0), 125.0, "A", STANDARD);
    aligned.alignment = Some(TextAlignment {
        mode: TextAlignmentMode::Align,
        second: p(5100.0, 0.0),
    });
    let aligned = Entity::Text(Box::new(aligned));
    ids.push(add(&mut doc, aligned, Some(50.0)));
    let fitting = doc.annotations_fitted(&ids, Paper);
    assert!(fitting.fitted.is_empty());
    assert_eq!((fitting.locked, fitting.fixed), (2, 1));
    assert_eq!((fitting.unscaled, fitting.count()), (0, 3));
}

#[test]
fn a_leader_and_its_text_go_together_by_the_arrowhead() {
    let (mut doc, _) = plan();
    // The arrow is in the detail, the text out of it.
    let words = MText::new(p(6000.0, 0.0), 125.0, "Note", STANDARD);
    let words = add(&mut doc, Entity::MText(Box::new(words)), Some(50.0));
    let mut leader = Leader::new(vec![p(5000.0, 0.0), p(5900.0, 0.0)], 125.0);
    leader.annotation = Some(words);
    let leader = add(&mut doc, Entity::Leader(Box::new(leader)), Some(50.0));
    let want = [
        (words, Some(50.0), Some(20.0)),
        (leader, Some(50.0), Some(20.0)),
    ];
    for one in [words, leader] {
        assert_eq!(sizes(&doc.annotations_fitted(&[one], Drawing)), want);
    }
}
