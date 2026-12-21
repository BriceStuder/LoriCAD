//! The scene one view draws, kept on the GPU and built again when the
//! drawing changes: on this thread for a small drawing, so an edit shows on
//! the next frame, and on a thread of its own for a large one, while the
//! scene before it is still drawn.

use std::collections::BTreeSet;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

use egui_wgpu::wgpu;
use loricad_core::{Bounds, Document, EntityId, LayerId};

use super::detail::{Detail, Finer};
use super::lines::{self, Pipeline, TextDraw, ViewBinding};
use super::marks::{self, Marks};
use super::scene::{self, Scene};
use super::Gpu;

/// Up to this many objects the scene is built on the UI thread (a few
/// milliseconds), so an edit shows on the very next frame.
const BUILD_HERE_UP_TO: usize = 20_000;

/// What a scene was built from: the drawing's token and the layers frozen.
pub(crate) type Key = ((u64, u64), Vec<LayerId>);

/// A scene on the GPU.
pub(crate) struct Shown {
    pub scene: Scene,
    pub segments: Option<Arc<wgpu::Buffer>>,
    pub dashed: Option<Arc<wgpu::Buffer>>,
    /// Its fills, as triangles of vertices.
    pub fills: Option<Arc<wgpu::Buffer>>,
    /// Its text, if it has any.
    pub text: Option<TextDraw>,
    /// Its linetypes, bound for the dashed pipeline.
    pub patterns: Arc<wgpu::BindGroup>,
    /// Its curves flattened again for the zoom (`detail.rs`).
    detail: Detail,
    /// Its uniform and the selection's marks.
    pub binding: Arc<ViewBinding>,
    /// The selection the marks were written for (its hash), and what of it
    /// is painted live.
    marked: Option<(u64, Marks)>,
}

impl Shown {
    /// Mark `selection` (of hash `hash`) when it differs from the one
    /// marked: what of it the GPU highlights, and the rest, painted live.
    pub fn mark(&mut self, gpu: &Gpu, (hash, selection): (u64, &BTreeSet<EntityId>)) {
        let current = matches!(&self.marked, Some((h, _)) if *h == hash);
        if !current {
            let made = marks::marks(&self.scene.owners, selection, self.binding.rows());
            self.binding.mark(&gpu.render.queue, &made.bits);
            self.marked = Some((hash, made));
        }
    }

    /// The selection as last marked.
    pub fn marks(&self) -> &Marks {
        self.marked.as_ref().map_or(&NO_MARKS, |(_, m)| m)
    }
}

static NO_MARKS: Marks = Marks {
    bits: Vec::new(),
    any: false,
    live: BTreeSet::new(),
};

#[derive(Default)]
pub(crate) struct Built {
    shown: Option<(Key, Shown)>,
    building: Option<(Key, Receiver<Scene>)>,
    pipeline: Option<Arc<Pipeline>>,
}

impl Built {
    /// Keep the scene up with the drawing as `key`: take a finished build,
    /// and start one when the drawing differs from what is shown and nothing
    /// is being built (one at a time; the newest wins).
    pub fn update(
        &mut self,
        gpu: &Gpu,
        ctx: &egui::Context,
        key: Key,
        document: &Document,
        shared: Option<Arc<Document>>,
    ) {
        if let Some((done, rx)) = self.building.take() {
            match rx.try_recv() {
                Ok(scene) => self.show(gpu, done, scene),
                Err(TryRecvError::Empty) => self.building = Some((done, rx)),
                Err(TryRecvError::Disconnected) => {}
            }
        }
        let current = self.shown.as_ref().is_some_and(|(k, _)| *k == key);
        if current || self.building.is_some() {
            return;
        }
        let shared = shared.filter(|d| std::ptr::eq(&**d, document));
        match shared {
            Some(shared) if document.objects().len() > BUILD_HERE_UP_TO => {
                let (tx, rx) = channel();
                let (frozen, ctx) = (key.1.clone(), ctx.clone());
                let filled = gpu.depth.is_some();
                let spawned = std::thread::Builder::new()
                    .name("loricad-gpu-scene".into())
                    .spawn(move || {
                        let _ = tx.send(scene::build_filled(&shared, &frozen, filled));
                        ctx.request_repaint();
                    });
                if spawned.is_ok() {
                    self.building = Some((key, rx));
                }
            }
            _ => {
                let scene = scene::build_filled(document, &key.1, gpu.depth.is_some());
                self.show(gpu, key, scene);
            }
        }
    }

    fn show(&mut self, gpu: &Gpu, key: Key, mut scene: Scene) {
        let device = &gpu.render.device;
        // More places than the largest texture holds: everything selected
        // is painted live.
        let rows = marks::rows(scene.orders);
        let most = device.limits().max_texture_dimension_2d;
        if rows > most {
            scene.owners.clear();
        }
        let segments = lines::upload(device, &scene.plain.segs).map(Arc::new);
        let dashed = lines::upload(device, &scene.dashed.segs).map(Arc::new);
        let fills = lines::upload(device, &scene.fills.verts).map(Arc::new);
        let glyphs = &scene.text;
        let text = lines::upload(device, &glyphs.placements).map(|placements| TextDraw {
            outlines: lines::upload(device, &glyphs.outlines).map(Arc::new),
            pens: lines::upload(device, &glyphs.pens).map(Arc::new),
            placements: Arc::new(placements),
            runs: Arc::new(glyphs.runs.clone()),
        });
        let pipeline = self.pipeline(gpu);
        let patterns = Arc::new(pipeline.patterns(device, &scene.patterns.rows));
        let binding = Arc::new(pipeline.view_binding(device, rows.min(most)));
        let detail = Detail::default();
        self.shown = Some((
            key,
            Shown {
                scene,
                segments,
                dashed,
                fills,
                text,
                patterns,
                detail,
                binding,
                marked: None,
            },
        ));
    }

    /// The shown scene's curves flattened for a camera of `zoom` showing
    /// `visible`, if they are to be drawn in place of the scene's own.
    pub fn finer(
        &mut self,
        gpu: &Gpu,
        ctx: &egui::Context,
        (document, shared): (&Document, Option<Arc<Document>>),
        zoom: f64,
        visible: &Bounds,
    ) -> Option<Finer> {
        let (_, shown) = self.shown.as_mut()?;
        let from = (&shown.scene, document, shared);
        shown.detail.update(gpu, ctx, from, zoom, visible)
    }

    /// The scene drawn now, if one is built.
    pub fn shown(&self) -> Option<&Shown> {
        self.shown.as_ref().map(|(_, s)| s)
    }

    pub fn shown_mut(&mut self) -> Option<&mut Shown> {
        self.shown.as_mut().map(|(_, s)| s)
    }

    /// The pipelines, made the first time.
    pub fn pipeline(&mut self, gpu: &Gpu) -> Arc<Pipeline> {
        let made = self.pipeline.get_or_insert_with(|| {
            let render = &gpu.render;
            let pipeline =
                Pipeline::new(&render.device, render.target_format, gpu.samples, gpu.depth);
            Arc::new(pipeline)
        });
        Arc::clone(made)
    }

    /// Let the scene go (the tiles draw now).
    pub fn clear(&mut self) {
        self.shown = None;
        self.building = None;
    }
}
