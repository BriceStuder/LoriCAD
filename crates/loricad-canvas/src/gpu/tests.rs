//! The scene the GPU draws, built from small drawings (no GPU needed), and
//! the layout the shader reads.

use std::sync::Arc;

use loricad_core::{
    Attributes, BlockDef, BlockEntity, BlockId, BlockObjectId, Bounds, Color, Document, Entity,
    Insert, Layer, LayerId, MText, Point, TextStyleId,
};

use super::lines::ViewUniform;
use super::scene::{self, Seg, FOREGROUND};
use super::Renderer;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn line(a: Point, b: Point) -> Entity {
    Entity::Line { start: a, end: b }
}

fn text(at: Point) -> Entity {
    Entity::MText(Box::new(MText::new(at, 2.5, "A", TextStyleId::STANDARD)))
}

/// Where segment `s` of `scene` starts and ends, in drawing coordinates.
fn ends(scene: &scene::Scene, s: &Seg) -> (Point, Point) {
    let o = scene.origin;
    let x = o.x + f64::from(s.hi[0]) + f64::from(s.lo[0]);
    let y = o.y + f64::from(s.hi[1]) + f64::from(s.lo[1]);
    (p(x, y), p(x + f64::from(s.d[0]), y + f64::from(s.d[1])))
}

#[test]
fn the_shader_reads_the_sizes_it_is_written_for() {
    // `lines.wgsl`: a segment is 44 bytes, a dashed one 68, a fill's vertex
    // 36, the view 144 (a multiple of 16).
    assert_eq!(std::mem::size_of::<Seg>(), 44);
    assert_eq!(std::mem::size_of::<super::dashes::DashSeg>(), 68);
    assert_eq!(std::mem::size_of::<super::fills::FillVertex>(), 36);
    assert_eq!(std::mem::size_of::<ViewUniform>(), 144);
}

#[test]
fn a_line_far_from_the_origin_keeps_a_doubles_precision() {
    // A survey drawing: coordinates in the millions, a line a millimetre long.
    let (a, b) = (
        p(4_512_345.678, 6_789_012.345),
        p(4_512_345.679, 6_789_012.346),
    );
    let doc = Document::from_entities([line(a, b), line(p(4_500_000.0, 6_780_000.0), a)]);
    let scene = scene::build(&doc, &[]);
    assert_eq!(scene.plain.segs.len(), 2);
    let found = scene
        .plain
        .segs
        .iter()
        .map(|s| ends(&scene, s))
        .any(|(s, e)| {
            (s.x - a.x).abs() < 1e-6
                && (s.y - a.y).abs() < 1e-6
                && (e.x - b.x).abs() < 1e-6
                && (e.y - b.y).abs() < 1e-6
        });
    assert!(found, "the short line's ends come back within a micrometre");
}

#[test]
fn the_two_parts_of_a_coordinate_add_up_to_it() {
    for v in [0.0, 1.0 / 3.0, 123_456_789.123_456, -9_876_543.21, 1e-9] {
        let (hi, lo) = scene::split(v);
        let back = f64::from(hi) + f64::from(lo);
        assert!((back - v).abs() <= v.abs() * 1e-13 + 1e-15, "{v}: {back}");
    }
}

#[test]
fn a_circle_is_a_closed_ring_of_short_segments() {
    let doc = Document::from_entities([Entity::Circle {
        center: p(0.0, 0.0),
        radius: 10.0,
    }]);
    let scene = scene::build(&doc, &[]);
    assert!(
        scene.plain.segs.len() > 32,
        "{} segments",
        scene.plain.segs.len()
    );
    assert!(scene.live.is_empty());
    for s in &scene.plain.segs {
        let (a, b) = ends(&scene, s);
        assert!((a.x.hypot(a.y) - 10.0).abs() < 1e-3);
        assert!((b.x.hypot(b.y) - 10.0).abs() < 1e-3);
    }
}

#[test]
fn what_the_gpu_does_not_draw_yet_is_left_to_paint_live() {
    let point = Entity::Point { at: p(0.0, 5.0) };
    let doc = Document::from_entities([line(p(0.0, 0.0), p(10.0, 0.0)), point]);
    let scene = scene::build(&doc, &[]);
    assert_eq!(scene.plain.segs.len(), 1, "only the plain line");
    assert!(scene.live.iter().all(|l| l.pieces.is_none()));
    assert_eq!(scene.live.len(), 1, "the point");
}

#[test]
fn a_block_reference_gives_its_lines_and_words_and_leaves_its_points() {
    let piece = |i: u64, entity: Entity| BlockEntity {
        id: BlockObjectId(i),
        entity,
        attrs: Attributes::on_layer(LayerId::DEFAULT),
    };
    let block = BlockDef {
        unit: Default::default(),
        id: BlockId(1),
        name: "Label".into(),
        base: p(0.0, 0.0),
        description: String::new(),
        entities: vec![
            piece(0, line(p(0.0, 0.0), p(5.0, 0.0))),
            piece(1, text(p(0.0, 1.0))),
            piece(2, Entity::Point { at: p(0.0, 2.0) }),
        ],
        dynamic: None,
    };
    let mut doc = Document::default();
    let id = doc.add(Entity::Insert(Box::new(Insert::new(
        Arc::new(block),
        p(100.0, 0.0),
    ))));
    let scene = scene::build(&doc, &[]);
    // The line, and the frame of the words (shown only while selected).
    let lines: Vec<&Seg> = scene.plain.segs.iter().filter(|s| s.weight > 0.0).collect();
    assert_eq!((lines.len(), scene.plain.segs.len()), (1, 5));
    let (a, b) = ends(&scene, lines[0]);
    assert!(
        (a.x - 100.0).abs() < 1e-9 && (b.x - 105.0).abs() < 1e-9,
        "placed"
    );
    assert!(!scene.text.placements.is_empty(), "the words");
    assert_eq!(scene.live.len(), 1);
    assert_eq!(
        (scene.live[0].id, scene.live[0].pieces.clone()),
        (id, Some(vec![2]))
    );
}

#[test]
fn colours_and_lineweights_come_from_the_object_or_its_layer() {
    let mut doc = Document::default();
    let red = doc.allocate_layer_id();
    let mut layer = Layer::new(red, "Red");
    layer.color = Color::Rgb(255, 0, 0);
    doc.push_layer(layer);
    doc.add_with(line(p(0.0, 0.0), p(1.0, 0.0)), Attributes::on_layer(red));
    doc.add(line(p(0.0, 1.0), p(1.0, 1.0)));
    let scene = scene::build(&doc, &[]);
    let mut colours: Vec<[u8; 4]> = scene.plain.segs.iter().map(|s| s.rgba).collect();
    colours.sort();
    assert_eq!(colours, vec![FOREGROUND, [255, 0, 0, 255]]);
    assert!(scene.plain.segs.iter().all(|s| s.weight > 0.0));
}

#[test]
fn a_layouts_sheet_is_a_scene_of_its_own() {
    let mut doc = Document::default();
    doc.add(line(p(0.0, 0.0), p(1000.0, 0.0)));
    let (sheet, _) = doc.add_new_layout("Sheet", 297.0, 210.0);
    doc.set_active_layout(Some(sheet));
    doc.add(line(p(10.0, 10.0), p(20.0, 10.0)));
    let lines = |space| {
        let scene = scene::build_filled(&doc, (space, &[]), true);
        let segs: Vec<(Point, Point)> =
            (scene.plain.segs.iter()).map(|s| ends(&scene, s)).collect();
        segs
    };
    let model = lines(None);
    assert_eq!(model.len(), 1);
    assert!((model[0].1.x - 1000.0).abs() < 1e-9, "the model's line");
    let paper = lines(Some(sheet));
    assert_eq!(paper.len(), 1, "the sheet's line (its viewport is live)");
    assert!((paper[0].1.x - 20.0).abs() < 1e-9);
}

#[test]
fn hidden_and_frozen_layers_are_left_out() {
    let mut doc = Document::default();
    let (off, frozen) = (doc.allocate_layer_id(), doc.allocate_layer_id());
    let mut layer = Layer::new(off, "Off");
    layer.on = false;
    doc.push_layer(layer);
    doc.push_layer(Layer::new(frozen, "Frozen here"));
    doc.add_with(line(p(0.0, 0.0), p(1.0, 0.0)), Attributes::on_layer(off));
    doc.add_with(line(p(0.0, 1.0), p(1.0, 1.0)), Attributes::on_layer(frozen));
    doc.add(line(p(0.0, 2.0), p(1.0, 2.0)));
    assert_eq!(scene::build(&doc, &[frozen]).plain.segs.len(), 1);
    assert_eq!(scene::build(&doc, &[]).plain.segs.len(), 2);
}

#[test]
fn only_the_chunks_in_view_are_drawn() {
    // Lines along a 1,000-unit row: the view at one end sees few of them.
    let lines = (0..1000).map(|i| {
        let x = f64::from(i);
        line(p(x, 0.0), p(x + 0.5, 1.0))
    });
    let scene = scene::build(&Document::from_entities(lines), &[]);
    let count = |b: Bounds| -> u32 {
        scene::visible(&scene.plain.chunks, &b)
            .iter()
            .map(|r| r.end - r.start)
            .sum()
    };
    assert_eq!(
        count(Bounds::from_points(p(-10.0, -10.0), p(2000.0, 10.0))),
        1000
    );
    let few = count(Bounds::from_points(p(0.0, 0.0), p(20.0, 1.0)));
    assert!(
        (20..=60).contains(&few),
        "{few} segments drawn for 20 units"
    );
    assert_eq!(
        count(Bounds::from_points(p(5000.0, 0.0), p(6000.0, 1.0))),
        0
    );
}

#[test]
fn the_tiles_draw_unless_the_gpu_is_chosen_and_there() {
    for renderer in [Renderer::Tiles, Renderer::Gpu, Renderer::Automatic] {
        assert!(!renderer.uses_gpu(None), "{renderer:?} without graphics");
    }
    assert_eq!(Renderer::default(), Renderer::Tiles, "tiles until step 8");
}
