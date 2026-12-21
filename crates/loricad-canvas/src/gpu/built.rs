//! The scenes kept on the GPU, one for each space and set of frozen layers
//! drawn (the model tab, and each viewport and sheet of a layout), shared by
//! every place that shows the same: built again when the drawing changes, on
//! this thread for a small drawing, so an edit shows on the next frame, and
//! on a thread of its own for a large one, while the scene before it is
//! still drawn. What each place keeps of its own is in `site.rs`.

use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

use egui_wgpu::wgpu;
use loricad_core::{Document, LayerId, LayoutId};

use super::lines::{self, Pipeline, TextDraw};
use super::marks;
use super::scene::{self, Scene};
use super::Gpu;

/// Up to this many objects the scene is built on the UI thread (a few
/// milliseconds), so an edit shows on the very next frame.
const BUILD_HERE_UP_TO: usize = 20_000;

/// What a scene shows: a space (the model, or a layout's paper space) with
/// some layers frozen.
pub(crate) type Source = (Option<LayoutId>, Vec<LayerId>);

/// What a scene was built from: the drawing's token and what it shows.
pub(crate) type Key = ((u64, u64), Source);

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
    /// The rows of its selection's marks (`marks::rows`, at most what the
    /// largest texture holds).
    pub rows: u32,
}

/// One source's scene: the one shown, and the one being built.
#[derive(Default)]
pub(crate) struct Built {
    shown: Option<(Key, Arc<Shown>)>,
    building: Option<(Key, Receiver<Scene>)>,
    /// The pass it was last drawn in, so one no longer drawn is let go.
    pub used: u64,
}

impl Built {
    /// Keep the scene up with the drawing as `key`: take a finished build,
    /// and start one when the drawing differs from what is shown and nothing
    /// is being built (one at a time; the newest wins).
    pub fn update(
        &mut self,
        (gpu, pipeline): (&Gpu, &Pipeline),
        ctx: &egui::Context,
        key: Key,
        (document, shared): (&Document, Option<Arc<Document>>),
    ) {
        if let Some((done, rx)) = self.building.take() {
            match rx.try_recv() {
                Ok(scene) => self.show((gpu, pipeline), done, scene),
                Err(TryRecvError::Empty) => self.building = Some((done, rx)),
                Err(TryRecvError::Disconnected) => {}
            }
        }
        let current = self.shown.as_ref().is_some_and(|(k, _)| *k == key);
        if current || self.building.is_some() {
            return;
        }
        let shared = shared.filter(|d| std::ptr::eq(&**d, document));
        let filled = gpu.depth.is_some();
        match shared {
            Some(shared) if document.objects().len() > BUILD_HERE_UP_TO => {
                let (tx, rx) = channel();
                let ((space, frozen), ctx) = (key.1.clone(), ctx.clone());
                let spawned = std::thread::Builder::new()
                    .name("loricad-gpu-scene".into())
                    .spawn(move || {
                        let scene = scene::build_filled(&shared, (space, &frozen), filled);
                        let _ = tx.send(scene);
                        ctx.request_repaint();
                    });
                if spawned.is_ok() {
                    self.building = Some((key, rx));
                }
            }
            _ => {
                let (space, frozen) = &key.1;
                let scene = scene::build_filled(document, (*space, frozen), filled);
                self.show((gpu, pipeline), key, scene);
            }
        }
    }

    fn show(&mut self, (gpu, pipeline): (&Gpu, &Pipeline), key: Key, mut scene: Scene) {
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
        let patterns = Arc::new(pipeline.patterns(device, &scene.patterns.rows));
        let shown = Shown {
            scene,
            segments,
            dashed,
            fills,
            text,
            patterns,
            rows: rows.min(most),
        };
        self.shown = Some((key, Arc::new(shown)));
    }

    /// The scene drawn now, if one is built.
    pub fn shown(&self) -> Option<&Arc<Shown>> {
        self.shown.as_ref().map(|(_, s)| s)
    }
}
