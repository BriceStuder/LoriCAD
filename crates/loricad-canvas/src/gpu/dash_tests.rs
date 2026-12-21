//! Linetypes on the GPU: the fitting the shader is given puts every dash and
//! dot where `linetype::dash::fit` (and so the tiles) puts them, and the
//! scene sends a dashed path to the dashed segments.

use std::sync::Arc;

use loricad_core::linetype::dash::{self, Mark};
use loricad_core::StrokeElement::{Dash, Dot, Gap};
use loricad_core::{
    Attr, Attributes, BlockDef, BlockEntity, BlockId, BlockObjectId, Document, Entity, Insert,
    LayerId, LinetypeId, Point, StrokeElement,
};

use super::dashes::{self, Fit, Patterns, MOST_ELEMENTS};
use super::scene;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// What the shader works out at `s` along the path (`dashes` in
/// `lines.wgsl`, without the soft edges): on a dash, or how far the nearest
/// dot is.
fn shader(fit: Fit, elements: &[StrokeElement], s: f64) -> (bool, f64) {
    if fit.lo >= 0.0 && (s < fit.lo || s >= fit.hi) {
        return (true, f64::INFINITY);
    }
    let size = |e: &StrokeElement| match e {
        Gap(g) => g * fit.scale * fit.stretch,
        e => e.length() * fit.scale,
    };
    let repeat: f64 = elements.iter().map(size).sum();
    let start = s - fit.lo.max(0.0);
    let u = start - repeat * (start / repeat).floor();
    let (mut on, mut dot, mut at) = (false, f64::INFINITY, 0.0);
    for e in elements {
        match e {
            Dash(_) => {
                on |= (-1..=1).any(|k| {
                    let w = u - f64::from(k) * repeat;
                    w >= at && w <= at + size(e)
                })
            }
            Dot => {
                let off = (u - at).abs();
                dot = dot.min(off.min(repeat - off));
            }
            Gap(_) => {}
        }
        at += size(e);
    }
    (on, dot)
}

fn check(length: f64, closed: bool, elements: &[StrokeElement], scale: f64) {
    let marks = dash::fit(length, closed, elements, scale);
    let fit = dashes::fit(length, closed, elements, scale);
    assert_eq!(
        marks.is_some(),
        fit.is_some(),
        "{length} {closed} {elements:?}"
    );
    let (Some(marks), Some(fit)) = (marks, fit) else {
        return;
    };
    let near_edge = |s: f64| {
        marks.iter().any(|m| match *m {
            Mark::Dash { from, to } => (s - from).abs() < 1e-6 || (s - to).abs() < 1e-6,
            Mark::Dot(_) => false,
        })
    };
    for i in 0..2000 {
        let s = length * (f64::from(i) + 0.37) / 2000.0;
        if near_edge(s) {
            continue;
        }
        let want =
            (marks.iter()).any(|m| matches!(*m, Mark::Dash { from, to } if s >= from && s <= to));
        let (on, _) = shader(fit, elements, s);
        assert_eq!(on, want, "at {s} of {length} ({closed}, {elements:?})");
    }
    for m in &marks {
        if let Mark::Dot(at) = *m {
            let (_, off) = shader(fit, elements, at);
            assert!(off < 1e-6 * length.max(1.0), "the dot at {at} is {off} off");
        }
    }
}

#[test]
fn the_shader_lays_every_pattern_where_the_tiles_do() {
    let patterns: [&[StrokeElement]; 5] = [
        &[Dash(12.7), Gap(6.35)],
        &[Dash(12.7), Gap(6.35), Dot, Gap(6.35)],
        &[Dot, Gap(6.35)],
        &[Gap(2.0), Dash(4.0)],
        &[Dash(2.0), Gap(2.0), Dash(2.0)],
    ];
    for elements in patterns {
        for length in [10.0, 19.05, 20.0, 57.3, 100.0, 1234.5] {
            for closed in [false, true] {
                for scale in [0.5, 1.0, 3.0] {
                    check(length, closed, elements, scale);
                }
            }
        }
    }
}

#[test]
fn a_path_too_short_or_too_long_for_its_pattern_is_drawn_solid() {
    let dashed = [Dash(12.7), Gap(6.35)];
    assert!(
        dashes::fit(10.0, false, &dashed, 1.0).is_none(),
        "shorter than a repeat"
    );
    assert!(
        dashes::fit(1e7, false, &dashed, 1.0).is_none(),
        "too many dashes"
    );
    assert!(
        dashes::fit(100.0, false, &dashed, 0.0).is_none(),
        "no scale"
    );
}

#[test]
fn a_pattern_is_held_once_and_one_too_long_is_refused() {
    let mut patterns = Patterns::default();
    let dashed = [Dash(12.7), Gap(6.35)];
    assert_eq!(patterns.index(LinetypeId::DASHED, &dashed), Some(0));
    assert_eq!(patterns.index(LinetypeId::DOT, &[Dot, Gap(1.0)]), Some(1));
    assert_eq!(patterns.index(LinetypeId::DASHED, &dashed), Some(0));
    assert_eq!(patterns.rows.len(), 8);
    assert_eq!(patterns.rows[0], [2.0, 19.05, 0.0, 0.0]);
    assert_eq!(patterns.rows[1], [12.7, -6.35, 0.0, 0.0]);
    let long = vec![Dash(1.0); MOST_ELEMENTS + 1];
    assert_eq!(patterns.index(LinetypeId(99), &long), None);
    assert_eq!(patterns.known(LinetypeId(99)), None);
}

fn dashed_attrs() -> Attributes {
    let mut attrs = Attributes::on_layer(LayerId::DEFAULT);
    attrs.linetype = Attr::Set(LinetypeId::DASHED);
    attrs
}

#[test]
fn a_dashed_line_goes_to_the_dashed_segments() {
    let mut doc = Document::default();
    let long = Entity::Line {
        start: p(0.0, 0.0),
        end: p(100.0, 0.0),
    };
    let short = Entity::Line {
        start: p(0.0, 5.0),
        end: p(1.0, 5.0),
    };
    doc.add_with(long, dashed_attrs());
    doc.add_with(short, dashed_attrs());
    let scene = scene::build(&doc, &[]);
    assert!(scene.live.is_empty());
    assert_eq!(scene.dashed.segs.len(), 1, "the long line");
    assert_eq!(
        scene.plain.segs.len(),
        1,
        "the short one, too short for a repeat: solid"
    );
    let s = scene.dashed.segs[0];
    assert_eq!((s.dist, s.pattern), (0.0, 0));
    assert!(
        s.lo >= 0.0 && s.hi > s.lo,
        "an open path starting with a dash: {s:?}"
    );
    assert_eq!(scene.patterns.rows.len(), 4);
}

#[test]
fn a_polyline_restarts_its_pattern_on_each_side_unless_continuous() {
    let square = || Entity::Polyline {
        points: vec![p(0.0, 0.0), p(100.0, 0.0), p(100.0, 100.0), p(0.0, 100.0)],
        closed: true,
        bulges: Vec::new(),
        widths: Vec::new(),
    };
    let mut doc = Document::default();
    doc.add_with(square(), dashed_attrs());
    let dists = |doc: &Document| -> Vec<f32> {
        let mut d: Vec<f32> = scene::build(doc, &[])
            .dashed
            .segs
            .iter()
            .map(|s| s.dist)
            .collect();
        d.sort_by(f32::total_cmp);
        d
    };
    assert_eq!(dists(&doc), [0.0; 4], "one path a side");
    let mut doc = Document::default();
    let mut attrs = dashed_attrs();
    attrs.continuous_generation = true;
    doc.add_with(square(), attrs);
    assert_eq!(dists(&doc), [0.0, 100.0, 200.0, 300.0], "one path round");
}

#[test]
fn a_dashed_piece_of_a_block_is_dashed() {
    let block = BlockDef {
        unit: Default::default(),
        id: BlockId(1),
        name: "Fence".into(),
        base: p(0.0, 0.0),
        description: String::new(),
        entities: vec![BlockEntity {
            id: BlockObjectId(0),
            entity: Entity::Line {
                start: p(0.0, 0.0),
                end: p(100.0, 0.0),
            },
            attrs: dashed_attrs(),
        }],
        dynamic: None,
    };
    let mut doc = Document::default();
    doc.add(Entity::Insert(Box::new(Insert::new(
        Arc::new(block),
        p(0.0, 0.0),
    ))));
    let scene = scene::build(&doc, &[]);
    assert_eq!(scene.dashed.segs.len(), 1);
    assert!(scene.plain.segs.is_empty() && scene.live.is_empty());
}
