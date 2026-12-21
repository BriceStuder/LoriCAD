//! Fills in the scene: solid hatches, the wide parts of polylines and the
//! masks behind text become triangles, each with its place in the drawing
//! order (no GPU needed).

use loricad_core::hatch::{HatchBoundary, HatchFill, HatchLoop, HatchLoopFlags, HatchPolyline};
use loricad_core::mtext::{BackgroundFill, MTextBackground};
use loricad_core::{Document, Entity, HatchEntity, MText, Point, TextStyleId};

use super::fills::BACKGROUND;
use super::scene;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn square_hatch(fill: HatchFill) -> Entity {
    let square = HatchLoop {
        flags: HatchLoopFlags::default(),
        boundary: HatchBoundary::Polyline(HatchPolyline {
            vertices: vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)],
            bulges: Vec::new(),
            closed: true,
        }),
        sources: Vec::new(),
    };
    Entity::Hatch(Box::new(HatchEntity::new(vec![square], fill)))
}

fn line(a: Point, b: Point) -> Entity {
    Entity::Line { start: a, end: b }
}

/// The area the fills of `scene` cover, in drawing units.
fn area(scene: &scene::Scene) -> f64 {
    let o = scene.origin;
    let at = |v: &super::fills::FillVertex| {
        let x = o.x + f64::from(v.hi[0]) + f64::from(v.lo[0]);
        let y = o.y + f64::from(v.hi[1]) + f64::from(v.lo[1]);
        (x, y)
    };
    let verts = &scene.fills.verts;
    verts
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            let ((ax, ay), (bx, by), (cx, cy)) = (at(&t[0]), at(&t[1]), at(&t[2]));
            ((bx - ax) * (cy - ay) - (cx - ax) * (by - ay)).abs() / 2.0
        })
        .sum()
}

#[test]
fn a_solid_hatch_is_filled_by_the_gpu() {
    let doc = Document::from_entities([square_hatch(HatchFill::Solid)]);
    let scene = scene::build(&doc, &[]);
    assert!(scene.live.is_empty(), "nothing left to paint live");
    assert!((area(&scene) - 100.0).abs() < 1e-6, "{}", area(&scene));
    let covered: u32 = scene
        .fills
        .chunks
        .iter()
        .map(|c| c.range.len() as u32)
        .sum();
    assert_eq!(
        covered as usize,
        scene.fills.verts.len(),
        "every triangle in a chunk"
    );
}

#[test]
fn a_pattern_hatch_is_still_painted_live() {
    use loricad_core::hatch::{builtin, HatchPattern, PatternType};
    let def = builtin().find("ANSI31").expect("a built-in pattern");
    let pattern =
        HatchPattern::from_definition(def, PatternType::Predefined, 1.0, 0.0, p(0.0, 0.0))
            .expect("made");
    let doc = Document::from_entities([square_hatch(HatchFill::Pattern(pattern))]);
    let scene = scene::build(&doc, &[]);
    assert_eq!(scene.live.len(), 1);
    assert!(scene.fills.verts.is_empty());
}

#[test]
fn a_wide_polyline_gives_its_middle_and_its_width() {
    let wide = Entity::Polyline {
        points: vec![p(0.0, 0.0), p(10.0, 0.0)],
        closed: false,
        bulges: Vec::new(),
        widths: vec![(2.0, 2.0), (2.0, 2.0)],
    };
    let doc = Document::from_entities([wide]);
    let scene = scene::build(&doc, &[]);
    assert!(scene.live.is_empty());
    assert_eq!(scene.plain.segs.len(), 1, "the middle line");
    assert!((area(&scene) - 20.0).abs() < 1e-6, "{}", area(&scene));
}

#[test]
fn the_mask_behind_text_is_filled_under_its_words() {
    let mut text = MText::new(p(0.0, 0.0), 2.5, "Mask", TextStyleId::STANDARD);
    text.background = Some(MTextBackground {
        fill: BackgroundFill::Window,
        scale: 1.5,
    });
    let doc = Document::from_entities([Entity::MText(Box::new(text))]);
    let scene = scene::build(&doc, &[]);
    assert!(scene.live.is_empty());
    assert_eq!(scene.text.placements.len(), 4, "the words");
    assert_eq!(scene.fills.verts.len(), 6, "a quad of two triangles");
    assert!(scene.fills.verts.iter().all(|v| v.rgba == BACKGROUND));
    let order = scene.fills.verts[0].order;
    assert!(scene.text.placements.iter().all(|g| g.order == order));
}

/// The place of the scene's line (not the hatch's outline, drawn only
/// while selected).
fn line_order(scene: &scene::Scene) -> Option<u32> {
    let mut lines = scene.plain.segs.iter().filter(|s| s.weight > 0.0);
    lines.next().map(|s| s.order)
}

#[test]
fn each_object_takes_its_place_in_the_drawing_order() {
    let mut doc = Document::from_entities([
        line(p(-5.0, 5.0), p(15.0, 5.0)),
        square_hatch(HatchFill::Solid),
    ]);
    let scene = scene::build(&doc, &[]);
    assert_eq!(scene.orders, 2);
    assert_eq!(line_order(&scene), Some(0), "the line first");
    assert!(
        scene.fills.verts.iter().all(|v| v.order == 1),
        "the hatch over it"
    );

    // DRAWORDER: bring the line to the front.
    let first = doc.objects()[0].id;
    let Some((_, line)) = doc.remove(first) else {
        panic!("the line is there");
    };
    doc.push(line);
    let scene = scene::build(&doc, &[]);
    assert_eq!(line_order(&scene), Some(1), "the line now over the hatch");
    assert!(scene.fills.verts.iter().all(|v| v.order == 0));
}

#[test]
fn without_a_depth_buffer_the_fills_are_painted_live() {
    let wide = Entity::Polyline {
        points: vec![p(0.0, 20.0), p(10.0, 20.0)],
        closed: false,
        bulges: Vec::new(),
        widths: vec![(2.0, 2.0), (2.0, 2.0)],
    };
    let mut text = MText::new(p(0.0, 30.0), 2.5, "Mask", TextStyleId::STANDARD);
    text.background = Some(MTextBackground {
        fill: BackgroundFill::Window,
        scale: 1.5,
    });
    let doc = Document::from_entities([
        square_hatch(HatchFill::Solid),
        wide,
        Entity::MText(Box::new(text)),
        line(p(0.0, 40.0), p(10.0, 40.0)),
    ]);
    let scene = scene::build_filled(&doc, (None, &[]), false);
    assert!(scene.fills.verts.is_empty());
    assert_eq!(
        scene.live.len(),
        3,
        "the hatch, the wide polyline and the text"
    );
    assert_eq!(scene.plain.segs.len(), 1, "only the plain line");
}
