//! Curves far zoomed in: the scene keeps them apart from straight lines, and
//! they are flattened again finely enough for the zoom.

use std::sync::Arc;

use loricad_core::{
    Attributes, BlockDef, BlockEntity, BlockId, BlockObjectId, Bounds, Document, Entity, Insert,
    LayerId, Point,
};

use super::detail::{around, tolerance_for, SAG_POINTS};
use super::scene::{self, Scene, Seg};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn ends(scene: &Scene, s: &Seg) -> (Point, Point) {
    let o = scene.origin;
    let x = o.x + f64::from(s.hi[0]) + f64::from(s.lo[0]);
    let y = o.y + f64::from(s.hi[1]) + f64::from(s.lo[1]);
    (p(x, y), p(x + f64::from(s.d[0]), y + f64::from(s.d[1])))
}

fn polyline(bulge: f64) -> Entity {
    Entity::Polyline {
        points: vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0)],
        closed: false,
        bulges: vec![bulge, 0.0, 0.0],
        widths: Vec::new(),
    }
}

/// How far a segment's middle sags inside the circle of `radius` about
/// `center`.
fn sag(scene: &Scene, s: &Seg, center: Point, radius: f64) -> f64 {
    let (a, b) = ends(scene, s);
    let mid = p((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
    radius - (mid.x - center.x).hypot(mid.y - center.y)
}

#[test]
fn curves_are_kept_apart_from_straight_lines() {
    let circle = Entity::Circle {
        center: p(50.0, 50.0),
        radius: 20.0,
    };
    let mut doc = Document::default();
    doc.add(Entity::Line {
        start: p(0.0, 0.0),
        end: p(100.0, 100.0),
    });
    let round = doc.add(circle);
    doc.add(polyline(0.0));
    let bulged = doc.add(polyline(0.5));
    let scene = scene::build(&doc, &[]);
    let ids: Vec<_> = scene.curves.iter().map(|c| (c.id, c.piece)).collect();
    assert_eq!(ids, [(round, None), (bulged, None)]);
    let all = Bounds::from_points(p(-1e6, -1e6), p(1e6, 1e6));
    let count = |chunks| -> u32 {
        let runs = scene::visible(chunks, &all);
        runs.iter().map(|r| r.end - r.start).sum()
    };
    let straight = count(&scene.plain.chunks);
    assert_eq!(
        straight,
        1 + 2,
        "the line and the plain polyline; a bulged one is a curve whole"
    );
    assert_eq!(
        count(&scene.plain.curve_chunks) as usize,
        scene.plain.segs.len() - 3
    );
    let first_curve = scene.plain.curve_chunks.iter().map(|c| c.range.start).min();
    assert_eq!(
        first_curve,
        Some(straight),
        "the curves follow the straight segments"
    );
}

#[test]
fn a_curve_flattened_again_keeps_within_the_finer_tolerance() {
    let (center, radius) = (p(0.0, 0.0), 1000.0);
    let doc = Document::from_entities([Entity::Circle { center, radius }]);
    let scene = scene::build(&doc, &[]);
    let coarse = scene.plain.segs.len();
    let worst = |segs: &[Seg]| {
        segs.iter()
            .map(|s| sag(&scene, s, center, radius))
            .fold(0.0, f64::max)
    };
    assert!(worst(&scene.plain.segs) <= scene.tolerance * 1.01);
    let tolerance = scene.tolerance / 100.0;
    let finer = scene::detail(
        &doc,
        &scene.curves,
        (scene.origin, &scene.patterns),
        tolerance,
    )
    .0;
    assert!(
        finer.len() > coarse * 5,
        "{} segments, from {coarse}",
        finer.len()
    );
    assert!(worst(&finer) <= tolerance * 1.01, "sags {}", worst(&finer));
}

#[test]
fn a_curve_inside_a_block_is_flattened_again_where_the_block_puts_it() {
    let arc = Entity::Arc {
        center: p(0.0, 0.0),
        radius: 5.0,
        start: 0.0,
        end: std::f64::consts::PI,
    };
    let block = BlockDef {
        unit: Default::default(),
        id: BlockId(1),
        name: "Hook".into(),
        base: p(0.0, 0.0),
        description: String::new(),
        entities: vec![BlockEntity {
            id: BlockObjectId(0),
            entity: arc,
            attrs: Attributes::on_layer(LayerId::DEFAULT),
        }],
        dynamic: None,
    };
    let mut doc = Document::default();
    let insert = Insert::new(Arc::new(block), p(100.0, 0.0));
    let id = doc.add(Entity::Insert(Box::new(insert)));
    let scene = scene::build(&doc, &[]);
    let refs: Vec<_> = scene.curves.iter().map(|c| (c.id, c.piece)).collect();
    assert_eq!(refs, [(id, Some(0))]);
    let finer = scene::detail(&doc, &scene.curves, (scene.origin, &scene.patterns), 1e-4).0;
    assert!(finer.len() > scene.plain.segs.len());
    for s in &finer {
        assert!(
            sag(&scene, s, p(100.0, 0.0), 5.0).abs() < 1e-3,
            "about the placed centre"
        );
    }
}

#[test]
fn a_curve_gone_from_the_drawing_is_skipped() {
    let mut doc = Document::default();
    let id = doc.add(Entity::Circle {
        center: p(0.0, 0.0),
        radius: 1.0,
    });
    let scene = scene::build(&doc, &[]);
    doc.remove(id);
    assert!(
        scene::detail(&doc, &scene.curves, (scene.origin, &scene.patterns), 1e-3)
            .0
            .is_empty()
    );
}

#[test]
fn one_tolerance_serves_a_whole_octave_of_zoom() {
    for zoom in [0.003, 1.0, 1.5, 7.9, 8.0, 1e5] {
        let sag = tolerance_for(zoom) * zoom;
        assert!(
            (SAG_POINTS / 2.0..=SAG_POINTS).contains(&sag),
            "zoom {zoom}: {sag}"
        );
    }
    assert_eq!(tolerance_for(4.0), tolerance_for(7.99));
    let view = Bounds::from_points(p(10.0, 20.0), p(30.0, 30.0));
    let region = around(&view);
    assert_eq!((region.min, region.max), (p(-10.0, 10.0), p(50.0, 40.0)));
}
