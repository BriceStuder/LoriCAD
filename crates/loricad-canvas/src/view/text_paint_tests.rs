//! Painting only the lines that reach the screen.

use std::collections::HashSet;

use egui::epaint::Primitive;
use egui::{Color32, Context, LayerId, Pos2, RawInput, Rect, Stroke, Vec2};
use loricad_core::mtext::{BackgroundFill, MTextBackground};
use loricad_core::{Color, Document, Entity, MText, Point, TextStyle, TextStyleId};

use super::text_mask::paint_mask;
use super::text_paint::paint_text;
use super::View;
use crate::camera::Camera;

/// Vertices submitted for `text` through `camera` into `rect`, as the exact
/// bits of each position.
fn painted(text: &MText, camera: &Camera, rect: Rect) -> Vec<[u32; 2]> {
    let layout = text.layout(&TextStyle::standard());
    let ctx = Context::default();
    let mut out = ctx.run_pass(
        RawInput {
            screen_rect: Some(rect),
            ..RawInput::default()
        },
        |ctx| {
            let painter = ctx.layer_painter(LayerId::background());
            paint_text(&painter, camera, rect, text, &layout, &|_| Color32::WHITE);
        },
    );
    out.textures_delta.clear();
    ctx.tessellate(out.shapes, 1.0)
        .iter()
        .flat_map(|m| match &m.primitive {
            Primitive::Mesh(mesh) => mesh.vertices.iter().map(|v| v.pos).collect(),
            Primitive::Callback(_) | Primitive::Clear(_) => Vec::new(),
        })
        .map(|p| [p.x.to_bits(), p.y.to_bits()])
        .collect()
}

fn long_text() -> MText {
    let contents = (0..60).map(|n| format!("line {n}")).collect::<Vec<_>>();
    MText::new(
        Point::new(0.0, 0.0),
        2.5,
        contents.join(r"\P"),
        TextStyleId::STANDARD,
    )
}

#[test]
fn zoomed_in_on_a_long_text_only_the_visible_lines_are_built() {
    let text = long_text();
    let big = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 4200.0));
    let small = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 80.0));
    // 40 px text, the camera on the top lines. The same camera into a tall
    // viewport shows far more of the text than into a short one.
    let camera = Camera {
        center: Point::new(30.0, -8.0),
        zoom: 16.0,
        twist: 0.0,
    };
    let all = painted(&text, &camera, big);
    let few = painted(&text, &camera, small);
    assert!(!few.is_empty());
    assert!(
        few.len() * 3 < all.len(),
        "{} against {}",
        few.len(),
        all.len()
    );
}

#[test]
fn what_reaches_the_screen_is_painted_exactly_as_without_the_shortcut() {
    // Every vertex of a triangle that is inside the short viewport when
    // everything is built must also be built when only what shows is.
    let text = long_text();
    let tall = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 4000.0));
    let view = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 120.0));
    let camera = Camera {
        center: Point::new(30.0, -3.0),
        zoom: 16.0,
        twist: 0.0,
    };
    // The same world point must land at the same pixel in both viewports.
    let shift = Vec2::new(0.0, (4000.0 - 120.0) / 2.0);
    let reference = painted(&text, &camera, tall);
    let culled: HashSet<[u32; 2]> = painted(&text, &camera, view)
        .into_iter()
        .map(|p| [p[0], p[1]])
        .collect();
    assert!(!culled.is_empty());
    // Positions differ between the two viewports by `shift`, so compare in
    // the short viewport's pixels.
    let inside = |p: Pos2| view.contains(p);
    let missing = reference
        .iter()
        .map(|b| Pos2::new(f32::from_bits(b[0]), f32::from_bits(b[1])) - shift)
        .filter(|p| inside(*p))
        .filter(|p| {
            !culled.iter().any(|c| {
                let q = Pos2::new(f32::from_bits(c[0]), f32::from_bits(c[1]));
                (q.x - p.x).abs() < 0.01 && (q.y - p.y).abs() < 0.01
            })
        })
        .count();
    assert_eq!(missing, 0);
}

/// A block reference under the pointer keeps the masks of what it holds.
#[test]
fn a_highlighted_piece_keeps_its_mask() {
    let style = loricad_core::DimStyle {
        text_fill: true,
        ..loricad_core::DimStyle::default()
    };
    let (a, b) = (Point::new(-40.0, 0.0), Point::new(40.0, 0.0));
    let dimension = loricad_core::Dimension::aligned(a, b, Point::new(0.0, 20.0), &style);
    let mut text = MText::new(Point::new(0.0, 0.0), 10.0, "135", TextStyleId::STANDARD);
    text.background = Some(MTextBackground {
        fill: BackgroundFill::Window,
        scale: 1.5,
    });
    let mut document = Document::default();
    document.add(Entity::Dimension(Box::new(dimension)));
    document.add(Entity::MText(Box::new(text)));
    let view = View::default();
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 400.0));
    let stroke = Stroke::new(1.0, Color32::RED);
    for piece in document.objects() {
        for (grounds, masks) in [(Some((Color32::BLUE, Color32::WHITE)), 1), (None, 0)] {
            let ctx = Context::default();
            let mut out = ctx.run_pass(RawInput::default(), |ctx| {
                let painter = ctx.layer_painter(LayerId::background());
                view.stroke_piece(&painter, rect, &document, piece, stroke, grounds);
            });
            out.textures_delta.clear();
            let painted = out
                .shapes
                .iter()
                .filter(|s| matches!(&s.shape, egui::Shape::Path(p) if p.fill == Color32::BLUE));
            assert_eq!(painted.count(), masks);
        }
    }
}

/// The mask behind a text reaches past it and is in its own colour.
#[test]
fn a_mask_is_painted_behind_the_text_in_its_colour() {
    let mut text = MText::new(Point::new(0.0, 0.0), 10.0, "135", TextStyleId::STANDARD);
    let layout = text.layout(&TextStyle::standard());
    assert_eq!(text.mask(&layout), None);
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 400.0));
    let camera = Camera {
        center: Point::new(0.0, 0.0),
        zoom: 2.0,
        twist: 0.0,
    };
    let yellow = Color::Rgb(255, 255, 0);
    for (fill, wanted) in [
        (BackgroundFill::Window, Color32::BLUE),
        (
            BackgroundFill::Color(yellow),
            Color32::from_rgb(255, 255, 0),
        ),
    ] {
        text.background = Some(MTextBackground { fill, scale: 1.5 });
        let (corners, _) = text.mask(&layout).unwrap();
        assert!((corners[0].x + 5.0).abs() < 1e-9 && (corners[0].y - 5.0).abs() < 1e-9);
        assert!((corners[1].x - layout.frame_width - 5.0).abs() < 1e-9);
        let ctx = Context::default();
        let mut out = ctx.run_pass(RawInput::default(), |ctx| {
            let painter = ctx.layer_painter(LayerId::background());
            let grounds = (Color32::BLUE, Color32::WHITE);
            paint_mask(&painter, &camera, rect, &text, &layout, grounds);
        });
        out.textures_delta.clear();
        let painted = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Path(p) => Some(p.fill),
            _ => None,
        });
        assert_eq!(painted, Some(wanted));
    }
}
