//! The drawing drawn by the GPU (see `gpu/`), in the model tab and in each
//! viewport and sheet of a layout: the scene's lines, fills and text through
//! a paint callback at this frame's camera, clipped as the painter is, with
//! the selection marked for the shaders to highlight (`gpu/marks.rs`); what
//! the GPU does not draw or highlight yet, and the object under the pointer,
//! painted live over them, as the tiles have them. Until a place's first
//! scene is built the tiles draw it.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};

use egui::Painter;
use loricad_core::Bounds;

use super::entity_paint::Highlights;
use super::*;
use std::sync::Arc;

use egui_wgpu::wgpu;

use crate::gpu::{scene, Built, Draw, Gpu, Pipeline, Renderer, Runs, Site, Source, ViewUniform};
use crate::layer_cache::{selection_hash, Slot};

/// A scene or a place not drawn for this many passes is let go, as the
/// tiles' stores are.
const IDLE_PASSES: u64 = 600;

/// The widest a line is drawn on either side, in points, so a chunk just off
/// the screen whose lines reach onto it is still drawn.
const REACH_POINTS: f64 = 16.0;

/// The width of a plain line in points (`entity_paint::PLAIN_LINE_PX`).
const PLAIN_POINTS: f32 = 1.5;

/// The view's choice of renderer and what it keeps on the GPU.
#[derive(Default)]
pub(super) struct GpuView {
    gpu: Option<Gpu>,
    renderer: Renderer,
    pipeline: RefCell<Option<Arc<Pipeline>>>,
    /// The scenes, one for each space and set of frozen layers drawn.
    scenes: RefCell<HashMap<Source, Built>>,
    /// What each place drawn keeps of its own.
    sites: RefCell<HashMap<Slot, Site>>,
    /// Set while the objects the GPU does not draw are painted: the masks
    /// behind their text are drawn by the GPU at the text's place in the
    /// drawing order, so they are not painted again.
    masks: Cell<bool>,
}

impl View {
    /// The graphics the window is drawn with (none: the tiles always draw)
    /// and the user's choice of renderer.
    pub fn set_gpu(&mut self, gpu: Option<Gpu>, renderer: Renderer) {
        if !renderer.uses_gpu(gpu.as_ref()) {
            self.gpu.scenes.get_mut().clear();
            self.gpu.sites.get_mut().clear();
        }
        self.gpu.gpu = gpu;
        self.gpu.renderer = renderer;
    }

    /// Whether the GPU draws the model tab now: chosen, and its scene built.
    /// A zoom then shows at once and nothing waits for tiles.
    pub(super) fn gpu_draws(&self) -> bool {
        let chosen = self.gpu.renderer.uses_gpu(self.gpu.gpu.as_ref());
        chosen && self.space == Space::Model && self.gpu.sites.borrow().contains_key(&Slot::Model)
    }

    /// The pipelines, made the first time.
    fn gpu_pipeline(&self, gpu: &Gpu) -> Arc<Pipeline> {
        let mut kept = self.gpu.pipeline.borrow_mut();
        let made = kept.get_or_insert_with(|| {
            let render = &gpu.render;
            let pipeline =
                Pipeline::new(&render.device, render.target_format, gpu.samples, gpu.depth);
            Arc::new(pipeline)
        });
        Arc::clone(made)
    }

    /// The scene of `source` as far as it is built, kept up with the
    /// drawing; scenes no longer drawn are let go.
    fn gpu_scene(
        &self,
        (gpu, pipeline): (&Gpu, &Pipeline),
        ctx: &egui::Context,
        (token, source): ((u64, u64), Source),
        document: &Document,
    ) -> Option<Arc<crate::gpu::Shown>> {
        let pass = ctx.cumulative_pass_nr();
        let mut scenes = self.gpu.scenes.borrow_mut();
        scenes.retain(|_, b| pass.saturating_sub(b.used) < IDLE_PASSES);
        let built = scenes.entry(source.clone()).or_default();
        built.used = pass;
        let from = (document, self.shared_document.upgrade());
        built.update((gpu, pipeline), ctx, (token, source), from);
        built.shown().cloned()
    }

    /// Whether the mask behind a paragraph of text is drawn by the GPU, and
    /// is not to be painted with the text.
    pub(super) fn gpu_draws_masks(&self) -> bool {
        self.gpu.masks.get()
    }

    /// The lines of `space` drawn by the GPU in `slot` through the camera,
    /// with the highlights; false, drawing nothing, when the tiles should
    /// draw them (not chosen, or no scene built yet).
    pub(super) fn paint_space_gpu(
        &self,
        slot: Slot,
        (painter, rect, style, document): (&Painter, Rect, &CanvasStyle, &Document),
        (space, frozen): (Option<LayoutId>, &[LayerId]),
        selection: &BTreeSet<EntityId>,
        hover: Option<EntityId>,
    ) -> bool {
        let gpu = self.gpu.gpu.as_ref();
        let (Some(gpu), Some(token)) = (gpu, self.document_token) else {
            return false;
        };
        if !self.gpu.renderer.uses_gpu(Some(gpu)) {
            // Fallen back to the tiles after an error: let the scenes go.
            self.gpu.scenes.borrow_mut().clear();
            self.gpu.sites.borrow_mut().clear();
            return false;
        }
        let ctx = painter.ctx();
        let pipeline = self.gpu_pipeline(gpu);
        let source = (token, (space, frozen.to_vec()));
        let Some(shown) = self.gpu_scene((gpu, &pipeline), ctx, source, document) else {
            return false;
        };
        self.tile_stores.borrow_mut().forget_slot(slot);
        let reach = REACH_POINTS / self.camera.zoom;
        let visible = grown(self.camera.visible_world(rect), reach);
        let (finer, binding, highlight, live_selected) = {
            let pass = ctx.cumulative_pass_nr();
            let mut sites = self.gpu.sites.borrow_mut();
            sites.retain(|_, s| pass.saturating_sub(s.used) < IDLE_PASSES);
            let site = sites
                .entry(slot)
                .or_insert_with(|| Site::new(gpu, &pipeline, &shown));
            if !site.shows(&shown) {
                *site = Site::new(gpu, &pipeline, &shown);
            }
            site.used = pass;
            site.mark(gpu, (selection_hash(selection), selection));
            let from = (document, self.shared_document.upgrade());
            let finer = site.finer(gpu, ctx, from, self.camera.zoom, &visible);
            let marks = site.marks();
            (finer, site.binding(), marks.any, marks.live.clone())
        };
        let scene = &shown.scene;
        let (plain_finer, dashed_finer) = match finer {
            Some(f) => (Some(f.plain), Some(f.dashed)),
            None => (None, None),
        };
        let parts = runs(&scene.plain, shown.segments.as_ref(), plain_finer, &visible);
        let dashed = runs(&scene.dashed, shown.dashed.as_ref(), dashed_finer, &visible);
        let mut fills = Runs::new();
        if let Some(buffer) = &shown.fills {
            let shown_runs = scene::visible(&scene.fills.chunks, &visible);
            if !shown_runs.is_empty() {
                fills.push((Arc::clone(buffer), shown_runs));
            }
        }
        let text = shown.text.clone();
        if !parts.is_empty() || !dashed.is_empty() || !fills.is_empty() || text.is_some() {
            let view = self.uniform(painter, rect, style, scene.origin);
            let hidden = self.hidden.and_then(|id| scene.owners.of(id));
            let view = ViewUniform {
                linear_target: u32::from(pipeline.linear_target()),
                orders: scene.orders,
                hidden: hidden.map_or([0, 0], |r| [r.start, r.end]),
                ..view
            };
            let patterns = Arc::clone(&shown.patterns);
            let draw = Draw {
                pipeline,
                binding,
                fills,
                parts,
                dashed: (!dashed.is_empty()).then_some((dashed, patterns)),
                text,
                highlight,
                view,
            };
            painter.add(egui_wgpu::Callback::new_paint_callback(rect, draw));
        }
        let none = BTreeSet::new();
        self.gpu.masks.set(gpu.depth.is_some());
        for live in shown
            .scene
            .live
            .iter()
            .filter(|l| l.bounds.intersects(&visible))
        {
            let Some(object) = document.object(live.id) else {
                continue;
            };
            match &live.pieces {
                None => {
                    self.paint_object(painter, rect, style, document, object, frozen, &none, None)
                }
                Some(only) => {
                    let kept = self
                        .insert_pieces
                        .borrow_mut()
                        .of(Some(token), document, object);
                    if let Some(pieces) = kept {
                        let pieces = (live.id, pieces.as_slice());
                        self.paint_insert_pieces(
                            painter,
                            rect,
                            style,
                            document,
                            pieces,
                            frozen,
                            Some(only),
                        );
                    }
                }
            }
        }
        self.gpu.masks.set(false);
        // The object under the pointer is painted live, and so is what of the
        // selection the GPU does not highlight; a circle's centre is shown.
        let args = (painter, rect, style, document);
        let hover = hover.filter(|h| !selection.contains(h));
        self.paint_highlights(args, space, frozen, &live_selected, hover, Highlights::All);
        true
    }

    /// What the shader is told: the camera, the canvas and the colours.
    fn uniform(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &CanvasStyle,
        origin: Point,
    ) -> ViewUniform {
        let ppp = painter.ctx().pixels_per_point();
        let (cx, lx) = scene::split(self.camera.center.x - origin.x);
        let (cy, ly) = scene::split(self.camera.center.y - origin.y);
        let turn = match self.camera.twist {
            0.0 => [1.0, 0.0],
            t => [t.cos() as f32, t.sin() as f32],
        };
        let colour = |c: egui::Color32| c.to_array().map(|c| f32::from(c) / 255.0);
        ViewUniform {
            center_hi: [cx, cy],
            center_lo: [lx, ly],
            viewport: [rect.width() * ppp, rect.height() * ppp],
            zoom: (self.camera.zoom * f64::from(ppp)) as f32,
            zoom_points: self.camera.zoom as f32,
            turn,
            ppp,
            plain: if self.lineweights { 0.0 } else { PLAIN_POINTS },
            foreground: colour(style.entity),
            background: colour(style.background),
            glow: HIGHLIGHT_WIDTH,
            selected: colour(style.selected),
            selected_glow: colour(style.selected_glow),
            ..Default::default()
        }
    }
}

/// The runs to draw of one kind of segment: the chunks in view of the
/// scene's buffer, the curves among them from `finer` instead when it is
/// given (`Some(None)`: no finer curves of this kind in view).
fn runs<S>(
    part: &scene::Part<S>,
    buffer: Option<&Arc<wgpu::Buffer>>,
    finer: Option<Option<(Arc<wgpu::Buffer>, u32)>>,
    visible: &Bounds,
) -> Runs {
    let mut out = Runs::new();
    if let Some(buffer) = buffer {
        let mut runs = scene::visible(&part.chunks, visible);
        if finer.is_none() {
            runs.extend(scene::visible(&part.curve_chunks, visible));
        }
        out.push((Arc::clone(buffer), runs));
    }
    if let Some(Some((buffer, count))) = finer {
        out.push((buffer, std::iter::once(0..count).collect()));
    }
    out.retain(|(_, runs)| !runs.is_empty());
    out
}

fn grown(b: Bounds, by: f64) -> Bounds {
    Bounds {
        min: Point::new(b.min.x - by, b.min.y - by),
        max: Point::new(b.max.x + by, b.max.y + by),
    }
}
