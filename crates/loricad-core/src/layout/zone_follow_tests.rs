//! Which annotations follow a viewport's new scale, and at what size.

use super::*;
use crate::{
    mleader::MLeaderStyle, DimStyle, Dimension, Leader, MLeader, MText, SingleLineText,
    TextAlignment, TextAlignmentMode, TextStyleId,
};

const STANDARD: TextStyleId = TextStyleId::STANDARD;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A square window `size` wide showing the model round `at`.
fn window(at: Point, size: f64, scale: f64) -> Viewport {
    let mut vp = Viewport::framing(p(200.0, 200.0), size, size, None);
    (vp.view_center, vp.scale) = (at, scale);
    vp
}

fn sheet(doc: &mut Document, name: &str, windows: &[Viewport]) -> Vec<ViewportId> {
    let (layout, first) = doc.add_new_layout(name, 594.0, 420.0);
    doc.remove(first);
    let ids = (windows.iter())
        .map(|w| doc.push_viewport(layout, w.clone()))
        .collect();
    doc.set_active_layout(None);
    ids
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

/// `id`'s viewport at another scale.
fn at(doc: &Document, id: ViewportId, scale: f64) -> (ViewportId, Viewport) {
    let mut vp = doc.viewport(id).unwrap().clone();
    vp.scale = scale;
    (id, vp)
}

fn ids(following: &ZoneFollowing) -> Vec<EntityId> {
    following.resized.iter().map(|(id, ..)| *id).collect()
}

fn height(entity: &Entity) -> f64 {
    match entity {
        Entity::Text(t) => t.placement.height,
        Entity::MText(t) => t.nominal_height,
        other => panic!("a text, not {other:?}"),
    }
}

/// A plan at 1:50, 20000 wide, with a detail at 1:20, 1000 wide, in it.
fn plan() -> (Document, Vec<ViewportId>) {
    let mut doc = Document::default();
    let windows = [
        window(p(0.0, 0.0), 400.0, 0.02),
        window(p(5000.0, 0.0), 50.0, 0.05),
    ];
    let ids = sheet(&mut doc, "Plan", &windows);
    (doc, ids)
}

#[test]
fn the_annotations_at_the_viewports_scale_follow_and_no_other() {
    let (mut doc, vp) = plan();
    let made = add(&mut doc, text(p(0.0, 0.0), 125.0), Some(50.0));
    // Of the plan, though it lies in the detail (the active zone made it).
    let over = add(&mut doc, text(p(5000.0, 0.0), 125.0), Some(50.0));
    add(&mut doc, text(p(5000.0, 0.0), 50.0), Some(20.0));
    add(&mut doc, text(p(0.0, 0.0), 125.0), None);
    let far = add(&mut doc, text(p(15000.0, 0.0), 125.0), Some(50.0));
    add(&mut doc, text(p(50000.0, 0.0), 125.0), Some(50.0));

    // At 1:100 the plan also shows the one that was just out of it.
    let following = doc.annotations_following(&[at(&doc, vp[0], 0.01)]);
    assert_eq!(ids(&following), [made, over, far]);
    let (_, entity, attrs) = &following.resized[0];
    assert_eq!(height(entity), 250.0);
    assert_eq!(attrs.annotation_scale, Some(100.0));

    let following = doc.annotations_following(&[at(&doc, vp[1], 0.1)]);
    assert_eq!(following.resized.len(), 1);
    assert_eq!(height(&following.resized[0].1), 25.0);

    // Same scale, or a view moved: nothing.
    let mut moved = at(&doc, vp[0], 0.02);
    moved.1.view_center = p(100.0, 0.0);
    assert!(doc.annotations_following(&[moved]).is_empty());
}

#[test]
fn a_sheet_that_still_shows_them_holds_the_annotations_until_it_changes_too() {
    let mut doc = Document::default();
    let one = sheet(&mut doc, "A1", &[window(p(0.0, 0.0), 400.0, 0.02)])[0];
    let two = sheet(&mut doc, "A3", &[window(p(0.0, 0.0), 300.0, 0.02)])[0];
    let made = add(&mut doc, text(p(0.0, 0.0), 125.0), Some(50.0));
    add(&mut doc, text(p(10.0, 0.0), 125.0), Some(50.0));
    // Beyond what the second sheet shows.
    let edge = add(&mut doc, text(p(9000.0, 0.0), 125.0), Some(50.0));

    let first = at(&doc, one, 0.01);
    let following = doc.annotations_following(std::slice::from_ref(&first));
    assert_eq!(ids(&following), [edge]);
    let held = Held {
        layout: "A3".to_owned(),
        scale: 0.02,
        count: 2,
    };
    assert_eq!(following.held, [held]);

    let both = [first.clone(), at(&doc, two, 0.01)];
    assert_eq!(doc.annotations_following(&both).resized.len(), 3);

    // One after the other: they follow the second.
    doc.replace(first.0, Entity::Viewport(Box::new(first.1)));
    let following = doc.annotations_following(&[at(&doc, two, 0.01)]);
    assert_eq!(ids(&following)[0], made);
    assert!(following.held.is_empty());
}

#[test]
fn a_viewport_that_does_not_show_an_annotation_neither_holds_nor_takes_it() {
    let mut doc = Document::default();
    let one = sheet(&mut doc, "A1", &[window(p(0.0, 0.0), 400.0, 0.02)])[0];
    let two = sheet(&mut doc, "A3", &[window(p(0.0, 0.0), 400.0, 0.02)])[0];
    let made = add(&mut doc, text(p(0.0, 0.0), 125.0), Some(50.0));
    let layer = doc.object(made).unwrap().attrs.layer;
    let set = |doc: &mut Document, id, change: &dyn Fn(&mut Viewport)| {
        let mut vp = doc.viewport(id).unwrap().clone();
        change(&mut vp);
        doc.replace(id, Entity::Viewport(Box::new(vp)));
    };
    set(&mut doc, two, &|v| v.set_frozen(&[layer], true));
    let following = doc.annotations_following(&[at(&doc, one, 0.01)]);
    assert_eq!(ids(&following), [made], "frozen in the other");
    let following = doc.annotations_following(&[at(&doc, two, 0.01)]);
    assert!(following.is_empty(), "frozen in the one that changes");

    set(&mut doc, two, &|v| {
        v.set_frozen(&[layer], false);
        v.on = false;
    });
    let following = doc.annotations_following(&[at(&doc, one, 0.01)]);
    assert_eq!(ids(&following), [made], "the other is off");
    assert!(doc.annotations_following(&[at(&doc, two, 0.01)]).is_empty());
}

#[test]
fn a_locked_layer_and_an_aligned_text_are_left_and_counted() {
    let (mut doc, vp) = plan();
    let mut aligned = SingleLineText::new(p(0.0, 0.0), 125.0, "A", STANDARD);
    aligned.alignment = Some(TextAlignment {
        mode: TextAlignmentMode::Align,
        second: p(500.0, 0.0),
    });
    add(&mut doc, Entity::Text(Box::new(aligned)), Some(50.0));
    let made = add(&mut doc, text(p(0.0, 0.0), 125.0), Some(50.0));
    let id = doc.allocate_layer_id();
    let mut layer = doc.layers()[0].clone();
    (layer.id, layer.name, layer.locked) = (id, "Locked".to_owned(), true);
    doc.push_layer(layer);
    let locked = add(&mut doc, text(p(0.0, 0.0), 125.0), Some(50.0));
    let mut attrs = doc.object(locked).unwrap().attrs.clone();
    attrs.layer = id;
    doc.replace_attrs(locked, attrs);

    let following = doc.annotations_following(&[at(&doc, vp[0], 0.01)]);
    assert_eq!(ids(&following), [made]);
    assert_eq!((following.locked, following.fixed), (1, 1));
}

#[test]
fn a_leader_and_its_text_go_together_from_the_arrowhead() {
    let (mut doc, vp) = plan();
    // The arrowhead is in the zone, the text out of it.
    let note = MText::new(p(10500.0, 0.0), 125.0, "Note", STANDARD);
    let note = add(&mut doc, Entity::MText(Box::new(note)), Some(50.0));
    let mut leader = Leader::new(vec![p(9000.0, 0.0), p(10400.0, 0.0)], 125.0);
    leader.annotation = Some(note);
    let leader = add(&mut doc, Entity::Leader(Box::new(leader)), Some(50.0));
    let following = doc.annotations_following(&[at(&doc, vp[0], 0.05)]);
    assert_eq!(ids(&following), [note, leader]);
    let Entity::Leader(l) = &following.resized[1].1 else {
        panic!("a leader");
    };
    assert_eq!(l.arrow_size, 50.0);
    assert_eq!(l.vertices, [p(9000.0, 0.0), p(10400.0, 0.0)]);
}

#[test]
fn sizes_change_and_what_is_measured_or_pointed_at_stays() {
    let style = DimStyle {
        scale: 50.0,
        ..DimStyle::default()
    };
    let mut dim = Dimension::aligned(p(0.0, 0.0), p(1000.0, 0.0), p(0.0, 500.0), &style);
    dim.text_pos = Some(p(300.0, 600.0));
    let resized =
        |d: &Dimension| match Entity::Dimension(Box::new(d.clone())).at_paper_unit(50.0, 20.0) {
            Some(Entity::Dimension(d)) => *d,
            other => panic!("a dimension, not {other:?}"),
        };
    let after = resized(&dim);
    assert_eq!(after.style.scale, 20.0);
    assert_eq!((&after.kind, after.text_pos), (&dim.kind, dim.text_pos));
    // One overridden by hand to twice the size stays twice the size.
    dim.style.scale = 100.0;
    assert_eq!(resized(&dim).style.scale, 40.0);

    let mut wide = MText::new(p(10.0, 20.0), 125.0, "A \\H250;B", STANDARD);
    wide.reference_width = 1000.0;
    let Some(Entity::MText(t)) = Entity::MText(Box::new(wide)).at_paper_unit(50.0, 20.0) else {
        panic!("a multiline text");
    };
    assert_eq!((t.nominal_height, t.reference_width), (50.0, 400.0));
    assert_eq!((t.insertion, &*t.contents), (p(10.0, 20.0), "A \\H100;B"));

    let mut fit = SingleLineText::new(p(0.0, 0.0), 125.0, "A", STANDARD);
    fit.alignment = Some(TextAlignment {
        mode: TextAlignmentMode::Fit,
        second: p(500.0, 0.0),
    });
    let Some(Entity::Text(t)) = Entity::Text(Box::new(fit)).at_paper_unit(50.0, 100.0) else {
        panic!("a text");
    };
    assert_eq!((t.placement.height, t.placement.width_factor), (250.0, 0.5));
}

#[test]
fn a_multileader_resized_is_the_one_its_style_makes_at_that_scale() {
    let points = vec![p(0.0, 0.0), p(900.0, 900.0)];
    let make = |scale: f64| {
        let style = MLeaderStyle {
            overall_scale: scale,
            ..MLeaderStyle::standard()
        };
        MLeader::build(&style, points.clone(), "Note").unwrap()
    };
    let resized = Entity::MLeader(Box::new(make(50.0))).at_paper_unit(50.0, 100.0);
    let (Some(Entity::MLeader(now)), want) = (resized, make(100.0)) else {
        panic!("a multileader");
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert_eq!(now.lines, want.lines);
    assert!(near(now.look.arrow_size, want.look.arrow_size));
    assert!(near(now.look.dogleg_length, want.look.dogleg_length));
    let (now, want) = (&now.text().unwrap().text, &want.text().unwrap().text);
    assert!(near(now.nominal_height, want.nominal_height));
    assert!(near(now.insertion.x, want.insertion.x) && near(now.insertion.y, want.insertion.y));
}

#[test]
fn a_viewport_zoomed_before_it_is_given_a_scale_still_takes_its_annotations() {
    let (mut doc, vp) = plan();
    let made = add(&mut doc, text(p(0.0, 0.0), 125.0), Some(50.0));
    let since = add(&mut doc, text(p(0.0, 0.0), 100.0), Some(40.0));
    let before = doc.viewport(vp[0]).unwrap().clone();
    let zoomed = |scale: f64, from: &Viewport| {
        let mut v = from.clone();
        v.scale = scale;
        v.zoomed_from(from)
    };
    // Notch by notch, it is the scale it was given that is remembered.
    let now = zoomed(0.025, &zoomed(0.022, &before));
    assert_eq!(now.given_scale, Some(0.02));
    assert_eq!(zoomed(0.02, &now), before, "back where it was");

    doc.replace(vp[0], Entity::Viewport(Box::new(now)));
    let give = |scale: f64| {
        let mut v = doc.viewport(vp[0]).unwrap().clone();
        v.give_scale(scale);
        doc.annotations_following(&[(vp[0], v)])
    };
    assert_eq!(ids(&give(0.05)), [made, since]);
    assert_eq!(ids(&give(0.02)), [since], "the scale it was given");
    assert_eq!(ids(&give(0.025)), [made], "the scale it was zoomed to");

    // It still holds for another sheet what was made at the scale given.
    let other = sheet(&mut doc, "A3", &[window(p(0.0, 0.0), 400.0, 0.02)])[0];
    let following = doc.annotations_following(&[at(&doc, other, 0.01)]);
    assert!(following.resized.is_empty());
    assert_eq!(following.held.len(), 1);
    assert!((following.held[0].scale - 0.02).abs() < 1e-12);
}

#[test]
fn viewports_enlarged_together_each_take_their_own_annotations() {
    let mut doc = Document::default();
    // The second comes to the scale the first one leaves, over the same place.
    let windows = [0.02, 0.01].map(|scale| window(p(0.0, 0.0), 200.0, scale));
    let vp = sheet(&mut doc, "Plan", &windows);
    let fine = add(&mut doc, text(p(0.0, 0.0), 125.0), Some(50.0));
    let coarse = add(&mut doc, text(p(0.0, 0.0), 250.0), Some(100.0));
    let both = [at(&doc, vp[0], 0.04), at(&doc, vp[1], 0.02)];
    let following = doc.annotations_following(&both);
    assert_eq!(ids(&following), [fine, coarse]);
    let heights: Vec<f64> = (following.resized.iter())
        .map(|(_, e, _)| height(e))
        .collect();
    assert!((heights[0] - 62.5).abs() < 1e-9 && (heights[1] - 125.0).abs() < 1e-9);
    assert!(following.held.is_empty());
    let scales: Vec<_> = following.scales.iter().map(|(_, n)| *n).collect();
    assert_eq!(scales, [1, 1]);

    // One that stays at that scale does hold them.
    let still = sheet(&mut doc, "A3", &windows[..1]);
    assert!(doc.viewport(still[0]).is_some());
    let following = doc.annotations_following(&both);
    assert_eq!(ids(&following), [coarse]);
    assert_eq!(following.held[0].layout, "A3");
}
