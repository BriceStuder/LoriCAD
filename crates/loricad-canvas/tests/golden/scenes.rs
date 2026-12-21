//! The drawings the golden pictures are made of: small, hand-made, and each
//! about one area of drawing (hatches, dimensions, linetypes, text, blocks,
//! curves), so a picture that changes says where to look.

use std::sync::Arc;

use loricad_core::hatch::{
    builtin, loops_and_sources, HatchFill, HatchGradient, HatchPattern, PatternType,
};
use loricad_core::{
    Attr, Attributes, BlockDef, BlockEntity, BlockObjectId, Color, DimStyle, Dimension, Document,
    Ellipse, Entity, HatchEntity, Insert, KnotParameterization, LayerId, LinetypeId, MText, Point,
    SingleLineText, Spline, TextStyleId,
};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Entity {
    Entity::Rectangle {
        min: p(x, y),
        max: p(x + w, y + h),
    }
}

fn dim(d: Dimension) -> Entity {
    Entity::Dimension(Box::new(d))
}

fn colored(rgb: [u8; 3]) -> Attributes {
    Attributes {
        color: Attr::Set(Color::Rgb(rgb[0], rgb[1], rgb[2])),
        ..Attributes::on_layer(LayerId::DEFAULT)
    }
}

/// A hatch of the areas `boundary` encloses (an outer one and islands),
/// with the boundary drawn too.
fn hatch(doc: &mut Document, boundary: &[Entity], fill: HatchFill) {
    let (loops, _) = loops_and_sources(boundary, 1e-9).expect("a closed boundary");
    let loops = loops.into_iter().map(|(l, _)| l).collect();
    let entity = Entity::Hatch(Box::new(HatchEntity::new(loops, fill)));
    doc.add_with(entity, colored([0, 160, 255]));
    for edge in boundary {
        doc.add(edge.clone());
    }
}

fn gradient(name: &str, angle: f64, shift: f64) -> HatchFill {
    HatchFill::Gradient(HatchGradient {
        name: name.into(),
        angle,
        shift,
        one_color: false,
        tint: 0.0,
        colors: vec![(0.0, [0, 0, 255]), (1.0, [255, 255, 0])],
    })
}

/// Pattern, user-defined, solid and gradient hatches, two with islands.
pub fn hatches() -> Document {
    let mut doc = Document::default();
    let ansi31 = builtin().find("ANSI31").expect("ANSI31 is built in");
    let named =
        HatchPattern::from_definition(ansi31, PatternType::Predefined, 8.0, 0.0, p(0.0, 0.0))
            .expect("a pattern");
    let island = Entity::Circle {
        center: p(15.0, 15.0),
        radius: 6.0,
    };
    hatch(
        &mut doc,
        &[rect(0.0, 0.0, 30.0, 30.0), island],
        HatchFill::Pattern(named),
    );
    let user =
        HatchPattern::user_defined(2.0, 30f64.to_radians(), true, p(0.0, 0.0)).expect("a pattern");
    hatch(
        &mut doc,
        &[rect(40.0, 0.0, 30.0, 30.0)],
        HatchFill::Pattern(user),
    );
    let disc = Entity::Circle {
        center: p(95.0, 15.0),
        radius: 15.0,
    };
    hatch(&mut doc, &[disc], HatchFill::Solid);
    hatch(
        &mut doc,
        &[rect(0.0, 40.0, 50.0, 30.0)],
        gradient("LINEAR", 0.0, 0.0),
    );
    let hole = rect(70.0, 50.0, 10.0, 10.0);
    let sphere = gradient("SPHERICAL", 0.0, 0.0);
    hatch(&mut doc, &[rect(60.0, 40.0, 30.0, 30.0), hole], sphere);
    let turned = gradient("CYLINDER", 45f64.to_radians(), 1.0);
    hatch(&mut doc, &[rect(100.0, 40.0, 25.0, 30.0)], turned);
    doc
}

/// Linear, aligned, radius, diameter and angular dimensions on simple shapes.
pub fn dimensions() -> Document {
    let mut doc = Document::default();
    let style = DimStyle::default();
    doc.add(rect(0.0, 0.0, 60.0, 30.0));
    doc.add(dim(Dimension::linear(
        p(0.0, 30.0),
        p(60.0, 30.0),
        p(0.0, 40.0),
        0.0,
        &style,
    )));
    let vertical = std::f64::consts::FRAC_PI_2;
    doc.add(dim(Dimension::linear(
        p(60.0, 0.0),
        p(60.0, 30.0),
        p(70.0, 0.0),
        vertical,
        &style,
    )));
    doc.add(Entity::Line {
        start: p(0.0, -35.0),
        end: p(50.0, -20.0),
    });
    doc.add(dim(Dimension::aligned(
        p(0.0, -35.0),
        p(50.0, -20.0),
        p(-3.0, -25.0),
        &style,
    )));
    doc.add(Entity::Circle {
        center: p(100.0, 20.0),
        radius: 12.0,
    });
    doc.add(dim(Dimension::radius(
        p(100.0, 20.0),
        p(108.5, 28.5),
        &style,
    )));
    doc.add(Entity::Circle {
        center: p(100.0, -15.0),
        radius: 10.0,
    });
    doc.add(dim(Dimension::diameter(
        p(100.0, -15.0),
        p(90.0, -15.0),
        &style,
    )));
    doc.add(Entity::Line {
        start: p(130.0, -20.0),
        end: p(170.0, -20.0),
    });
    doc.add(Entity::Line {
        start: p(130.0, -20.0),
        end: p(160.0, 10.0),
    });
    let arc_point = p(155.0, -8.0);
    let angular = Dimension::angular(
        p(130.0, -20.0),
        p(170.0, -20.0),
        p(160.0, 10.0),
        arc_point,
        true,
        &style,
    );
    doc.add(dim(angular));
    doc
}

/// Each built-in linetype on a line, and dashes along a circle and a
/// polyline with an arc.
pub fn linetypes() -> Document {
    let mut doc = Document::default();
    let kinds = [
        LinetypeId::DASHED,
        LinetypeId::DOT,
        LinetypeId::DASHDOT,
        LinetypeId::CENTER,
        LinetypeId::HIDDEN,
        LinetypeId::PHANTOM,
    ];
    for (i, kind) in kinds.into_iter().enumerate() {
        let y = 60.0 - i as f64 * 10.0;
        let attrs = Attributes {
            linetype: Attr::Set(kind),
            ..Attributes::on_layer(LayerId::DEFAULT)
        };
        let line = Entity::Line {
            start: p(0.0, y),
            end: p(160.0, y),
        };
        doc.add_with(line, attrs);
    }
    let dashed = Attributes {
        linetype: Attr::Set(LinetypeId::DASHED),
        ..colored([255, 96, 96])
    };
    let circle = Entity::Circle {
        center: p(200.0, 40.0),
        radius: 18.0,
    };
    doc.add_with(circle, dashed);
    let outline = Entity::Polyline {
        points: vec![p(180.0, 0.0), p(220.0, 0.0), p(220.0, 12.0), p(180.0, 12.0)],
        closed: true,
        bulges: vec![0.0, 0.5, 0.0, 0.0],
        widths: Vec::new(),
    };
    let generated = Attributes {
        linetype: Attr::Set(LinetypeId::CENTER),
        continuous_generation: true,
        ..colored([96, 255, 96])
    };
    doc.add_with(outline, generated);
    doc
}

/// Single-line text, turned text and multiline text with formatting.
pub fn text() -> Document {
    let mut doc = Document::default();
    let style = TextStyleId::STANDARD;
    let words = SingleLineText::new(p(0.0, 40.0), 6.0, "LoriCAD 0123456789", style);
    doc.add(Entity::Text(Box::new(words)));
    let mut turned = SingleLineText::new(p(100.0, 0.0), 4.0, "Turned 30°", style);
    turned.placement.rotation = 30f64.to_radians();
    doc.add(Entity::Text(Box::new(turned)));
    let lines = "Multiline text\\P{\\H1.5x;Larger} and {\\C1;red} words\\PThird line";
    let note = MText::new(p(0.0, 30.0), 4.0, lines, style);
    doc.add(Entity::MText(Box::new(note)));
    doc.add(rect(-2.0, -2.0, 150.0, 52.0));
    doc
}

/// One block, placed as it is, scaled, turned and mirrored, and inside
/// another block.
pub fn blocks() -> Document {
    let mut doc = Document::default();
    let piece = |id: u64, entity: Entity| {
        BlockEntity::new(
            BlockObjectId(id),
            entity,
            Attributes::on_layer(LayerId::DEFAULT),
        )
    };
    let arrow = Entity::Polyline {
        points: vec![
            p(0.0, 0.0),
            p(12.0, 0.0),
            p(12.0, -3.0),
            p(20.0, 4.0),
            p(12.0, 11.0),
            p(12.0, 8.0),
            p(0.0, 8.0),
        ],
        closed: true,
        bulges: Vec::new(),
        widths: Vec::new(),
    };
    let dot = Entity::Circle {
        center: p(4.0, 4.0),
        radius: 2.0,
    };
    let sign = Arc::new(BlockDef {
        id: doc.allocate_block_id(),
        name: "Sign".into(),
        base: p(0.0, 0.0),
        description: String::new(),
        unit: Default::default(),
        entities: vec![piece(1, arrow), piece(2, dot)],
        dynamic: None,
    });
    doc.push_block(sign.clone());
    let place = |at: Point, scale: (f64, f64), degrees: f64| {
        let mut insert = Insert::new(sign.clone(), at);
        (insert.scale_x, insert.scale_y) = scale;
        insert.rotation = degrees.to_radians();
        Entity::Insert(Box::new(insert))
    };
    doc.add(place(p(0.0, 0.0), (1.0, 1.0), 0.0));
    doc.add(place(p(30.0, 0.0), (2.0, 1.0), 0.0));
    doc.add(place(p(90.0, 0.0), (1.0, 1.0), 90.0));
    doc.add(place(p(120.0, 0.0), (-1.0, 1.0), 0.0));
    let pair = Arc::new(BlockDef {
        id: doc.allocate_block_id(),
        name: "Pair".into(),
        base: p(0.0, 0.0),
        description: String::new(),
        unit: Default::default(),
        entities: vec![
            piece(1, place(p(0.0, 0.0), (1.0, 1.0), 0.0)),
            piece(2, place(p(0.0, 15.0), (1.0, -1.0), 0.0)),
        ],
        dynamic: None,
    });
    doc.push_block(pair.clone());
    let mut nested = Insert::new(pair, p(40.0, 30.0));
    nested.rotation = -20f64.to_radians();
    doc.add(Entity::Insert(Box::new(nested)));
    doc
}

/// Arcs, an ellipse and an elliptical arc, a spline, and a wide polyline
/// with an arc segment and a taper.
pub fn curves() -> Document {
    let mut doc = Document::default();
    doc.add(Entity::Arc {
        center: p(15.0, 15.0),
        radius: 15.0,
        start: 0.0,
        end: 200f64.to_radians(),
    });
    let ellipse = Ellipse::full(p(55.0, 15.0), p(15.0, 5.0), 0.5).expect("an ellipse");
    doc.add(Entity::Ellipse(ellipse));
    let points = vec![p(80.0, 0.0), p(90.0, 25.0), p(105.0, 5.0), p(120.0, 30.0)];
    let spline = Spline::from_fit_points(points, KnotParameterization::Chord).expect("a spline");
    doc.add(Entity::Spline(Box::new(spline)));
    let wide = Entity::Polyline {
        points: vec![
            p(0.0, -30.0),
            p(40.0, -30.0),
            p(70.0, -15.0),
            p(110.0, -15.0),
        ],
        closed: false,
        bulges: vec![0.0, 0.6, 0.0, 0.0],
        widths: vec![(2.0, 2.0), (2.0, 4.0), (4.0, 0.0), (0.0, 0.0)],
    };
    doc.add_with(wide, colored([255, 200, 0]));
    doc
}
