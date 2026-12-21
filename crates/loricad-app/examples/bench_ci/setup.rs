//! The cases: each builds its drawing (not counted) and gives back the work
//! that is. Sizes are small enough that the whole set runs under valgrind in
//! a few minutes, and large enough that the work, not the start-up, is what
//! is counted. Renaming a case or changing what it does makes its kept count
//! meaningless: bless the counts again in the same change.

use std::collections::BTreeSet;

use eframe::egui::{self, Event, Pos2, RawInput, Rect, Vec2};
use loricad_canvas::{GridSettings, SnapModes, View};
use loricad_commands::{ModifyEntities, RemoveEntities, Session};
use loricad_core::hatch::{builtin, loops_and_sources, HatchFill, HatchPattern, PatternType};
use loricad_core::{Bounds, Document, Entity, HatchEntity, Point};
use loricad_files::{DxfFormat, FileFormat, NativeFormat};

use crate::scenes::{dashed, dimensions, generate, inserts, style};

pub type Work = Box<dyn FnMut()>;
/// A case: its name, and what builds its drawing and gives its work.
pub type Case = (&'static str, fn() -> Work);

pub const CASES: &[Case] = &[
    ("frame/plain-10k", || {
        frames(Document::from_entities(generate(10_000)))
    }),
    ("frame/dashed-10k", || {
        frames(dashed(
            &Document::from_entities(generate(10_000)),
            "DASHED",
            3.0,
        ))
    }),
    ("frame/dimensions-2k", || frames(dimensions(2_000))),
    ("frame/inserts-2k", || frames(inserts(2_000))),
    ("frame/hatches-300", || frames(hatches(300))),
    // The first frame, which builds each hatch's strokes and mesh.
    ("frame/hatches-first-300", || first_frame(hatches(300))),
    ("index/queries-50k", index_queries),
    ("edit/move-all-10k", move_all),
    ("edit/erase-all-10k", erase_all),
    ("dxf/write-inserts-2k", || {
        let doc = inserts(2_000);
        Box::new(move || {
            std::hint::black_box(DxfFormat.write(&doc).unwrap());
        })
    }),
    ("dxf/read-10k", || {
        let bytes = DxfFormat
            .write(&Document::from_entities(generate(10_000)))
            .unwrap()
            .bytes;
        Box::new(move || {
            std::hint::black_box(DxfFormat.read(&bytes).unwrap());
        })
    }),
    ("lcad/write-10k", || {
        let doc = Document::from_entities(generate(10_000));
        Box::new(move || {
            std::hint::black_box(NativeFormat.write(&doc).unwrap());
        })
    }),
    ("lcad/read-10k", || {
        let bytes = NativeFormat
            .write(&Document::from_entities(generate(10_000)))
            .unwrap()
            .bytes;
        Box::new(move || {
            std::hint::black_box(NativeFormat.read(&bytes).unwrap());
        })
    }),
    ("preview/plain-2k", || {
        let doc = Document::from_entities(generate(2_000));
        Box::new(move || {
            std::hint::black_box(loricad_canvas::preview::render(&doc).unwrap());
        })
    }),
];

/// Frames counted after the first, which builds what later frames reuse.
const FRAMES: usize = 3;
const SCREEN: Vec2 = Vec2::new(1600.0, 900.0);

/// The drawing at its extents, with the pointer moving over it (so hovering
/// and snapping are paid for), painted and tessellated.
fn frames(document: Document) -> Work {
    let mut frame = painter(document);
    frame(0);
    Box::new(move || {
        for n in 1..=FRAMES {
            frame(n);
        }
    })
}

/// One frame of a drawing nothing has been drawn of yet.
fn first_frame(document: Document) -> Work {
    let mut frame = painter(document);
    Box::new(move || frame(0))
}

/// Frame `n` of the drawing at its extents.
fn painter(document: Document) -> impl FnMut(usize) {
    let ctx = egui::Context::default();
    let mut view = View::default();
    view.request_zoom_extents();
    let (style, snap) = (style(), SnapModes::default());
    let grid = GridSettings {
        visible: true,
        spacing: 10.0,
    };
    let selection = BTreeSet::new();
    move |n: usize| {
        let pointer = Pos2::new(800.0 + n as f32 * 3.0, 450.0 + n as f32 * 2.0);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            events: vec![Event::PointerMoved(pointer)],
            ..Default::default()
        };
        let output = ctx.run_ui(input, |root| {
            egui::CentralPanel::default()
                .frame(egui::Frame::new())
                .show(root, |ui| {
                    view.show(ui, &style, &grid, &document, &selection, &snap);
                });
        });
        std::hint::black_box(ctx.tessellate(output.shapes, output.pixels_per_point));
    }
}

/// Rectangles of ANSI31 and solid circles over the sheet.
fn hatches(n: usize) -> Document {
    let ansi31 = builtin().find("ANSI31").unwrap();
    let pattern = HatchPattern::from_definition(
        ansi31,
        PatternType::Predefined,
        4.0,
        0.0,
        Point::new(0.0, 0.0),
    )
    .unwrap();
    let mut doc = Document::default();
    for i in 0..n {
        let (x, y) = ((i % 20) as f64 * 500.0, (i / 20) as f64 * 400.0);
        let (boundary, fill) = if i % 3 == 0 {
            let circle = Entity::Circle {
                center: Point::new(x + 150.0, y + 150.0),
                radius: 120.0,
            };
            (circle, HatchFill::Solid)
        } else {
            let rect = Entity::Rectangle {
                min: Point::new(x, y),
                max: Point::new(x + 400.0, y + 300.0),
            };
            (rect, HatchFill::Pattern(pattern.clone()))
        };
        let (loops, _) = loops_and_sources(std::slice::from_ref(&boundary), 1e-9).unwrap();
        let loops = loops.into_iter().map(|(l, _)| l).collect();
        doc.add(Entity::Hatch(Box::new(HatchEntity::new(loops, fill))));
        doc.add(boundary);
    }
    doc
}

/// A thousand window-sized queries of the spatial index over 50,000 objects.
fn index_queries() -> Work {
    let doc = Document::from_entities(generate(50_000));
    Box::new(move || {
        for i in 0..1_000 {
            let (x, y) = ((i % 40) as f64 * 250.0, (i / 40) as f64 * 240.0);
            let rect = Bounds::from_points(Point::new(x, y), Point::new(x + 300.0, y + 200.0));
            std::hint::black_box(doc.objects_intersecting(None, rect));
        }
    })
}

/// Move on a select-all, then its undo and redo.
fn move_all() -> Work {
    let mut session = Session::with_document(Document::from_entities(generate(10_000)));
    let changes: Vec<_> = session
        .document()
        .objects()
        .iter()
        .map(|o| (o.id, o.entity.translated(5.0, 5.0)))
        .collect();
    Box::new(move || {
        session.perform(ModifyEntities::new("Move", changes.clone()));
        session.undo();
        session.redo();
    })
}

/// Erase on a select-all, then its undo.
fn erase_all() -> Work {
    let mut session = Session::with_document(Document::from_entities(generate(10_000)));
    let ids: Vec<_> = session.document().objects().iter().map(|o| o.id).collect();
    Box::new(move || {
        session.perform(RemoveEntities::new(ids.clone()));
        session.undo();
    })
}
