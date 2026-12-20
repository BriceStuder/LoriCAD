//! Curves far zoomed in (step 2 of "Plan: GPU drawing"). The scene flattens
//! its curves once, for the whole drawing; zoomed in past the point where
//! that would show, the curves near the view are flattened again finely
//! enough for the zoom, as the tiles do (half a point of sag), and drawn in
//! place of the scene's own. One set is made for each octave of zoom and a
//! region three times the view across, so the wheel and small pans use it
//! again; a few curves are made on this thread, many on a thread of their
//! own while the coarser set (or the scene's) is drawn.

use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

use egui_wgpu::wgpu;
use loricad_core::{Bounds, Document, Point};

use super::dashes::DashSeg;
use super::lines;
use super::scene::{self, Curve, Scene, Seg};
use super::Gpu;

/// The most a flattened curve may stray from the true one, in points.
pub(crate) const SAG_POINTS: f64 = 0.5;

/// A set made for a coarser zoom is still drawn, while a finer one is made,
/// up to this many times `SAG_POINTS`.
const MAKESHIFT: f64 = 4.0;

/// Up to this many curves are flattened on the UI thread.
const MAKE_HERE_UP_TO: usize = 500;

/// What a set of curves was made for.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Want {
    /// In drawing units.
    tolerance: f64,
    region: Bounds,
}

struct Made {
    want: Want,
    finer: Finer,
}

/// What the thread sends back: the solid and the dashed segments.
type Segments = (Vec<Seg>, Vec<DashSeg>);

/// The finer curves of one scene.
#[derive(Default)]
pub(crate) struct Detail {
    shown: Option<Made>,
    building: Option<(Want, Receiver<Segments>)>,
}

/// What to draw in place of the scene's curves: buffers of solid and of
/// dashed segments, each with its count.
#[derive(Clone)]
pub(crate) struct Finer {
    pub plain: Option<(Arc<wgpu::Buffer>, u32)>,
    pub dashed: Option<(Arc<wgpu::Buffer>, u32)>,
}

impl Detail {
    /// The finer curves for a camera of `zoom` (points per drawing unit)
    /// showing `visible`, starting to make them when they are wanted; `None`
    /// when the scene's own curves are to be drawn (fine enough, or nothing
    /// finer made yet).
    pub fn update(
        &mut self,
        gpu: &Gpu,
        ctx: &egui::Context,
        (scene, document, shared): (&Scene, &Document, Option<Arc<Document>>),
        zoom: f64,
        visible: &Bounds,
    ) -> Option<Finer> {
        if scene.tolerance * zoom <= SAG_POINTS {
            *self = Detail::default();
            return None;
        }
        if let Some((want, rx)) = self.building.take() {
            match rx.try_recv() {
                Ok(segs) => self.show(gpu, want, segs),
                Err(TryRecvError::Empty) => self.building = Some((want, rx)),
                Err(TryRecvError::Disconnected) => {}
            }
        }
        let fits = |m: &Made, most: f64| {
            contains(&m.want.region, visible) && m.want.tolerance * zoom <= most
        };
        let right = self.shown.as_ref().is_some_and(|m| fits(m, SAG_POINTS));
        if !right && self.building.is_none() {
            let want = Want {
                tolerance: tolerance_for(zoom),
                region: around(visible),
            };
            let shared = shared.filter(|d| std::ptr::eq(&**d, document));
            self.make(gpu, ctx, want, (scene, document, shared));
        }
        let made = self.shown.as_ref()?;
        fits(made, SAG_POINTS * MAKESHIFT).then(|| made.finer.clone())
    }

    fn make(
        &mut self,
        gpu: &Gpu,
        ctx: &egui::Context,
        want: Want,
        (scene, document, shared): (&Scene, &Document, Option<Arc<Document>>),
    ) {
        let curves: Vec<Curve> = (scene.curves.iter())
            .filter(|c| c.bounds.intersects(&want.region))
            .cloned()
            .collect();
        let from = (scene.origin, scene.patterns.clone());
        match shared {
            Some(shared) if curves.len() > MAKE_HERE_UP_TO => {
                let (tx, rx) = channel();
                let ctx = ctx.clone();
                let spawned = std::thread::Builder::new()
                    .name("loricad-gpu-curves".into())
                    .spawn(move || {
                        let (origin, patterns) = (from.0, &from.1);
                        let segs =
                            scene::detail(&shared, &curves, (origin, patterns), want.tolerance);
                        let _ = tx.send(segs);
                        ctx.request_repaint();
                    });
                if spawned.is_ok() {
                    self.building = Some((want, rx));
                }
            }
            _ => {
                let at = (from.0, &from.1);
                let segs = scene::detail(document, &curves, at, want.tolerance);
                self.show(gpu, want, segs);
            }
        }
    }

    fn show(&mut self, gpu: &Gpu, want: Want, (plain, dashed): Segments) {
        let device = &gpu.render.device;
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let plain = lines::upload(device, &plain).map(|b| (Arc::new(b), count(plain.len())));
        let dashed = lines::upload(device, &dashed).map(|b| (Arc::new(b), count(dashed.len())));
        let finer = Finer { plain, dashed };
        self.shown = Some(Made { want, finer });
    }
}

/// The tolerance for the octave of zoom `zoom` is in: fine enough for the
/// top of the octave, so the whole octave uses one set.
pub(crate) fn tolerance_for(zoom: f64) -> f64 {
    let octave = zoom.max(f64::MIN_POSITIVE).log2().floor();
    SAG_POINTS / 2f64.powf(octave + 1.0)
}

/// The region a set is made for: the view and as much again on every side.
pub(crate) fn around(visible: &Bounds) -> Bounds {
    let (w, h) = (visible.max.x - visible.min.x, visible.max.y - visible.min.y);
    Bounds {
        min: Point::new(visible.min.x - w, visible.min.y - h),
        max: Point::new(visible.max.x + w, visible.max.y + h),
    }
}

fn contains(outer: &Bounds, inner: &Bounds) -> bool {
    outer.min.x <= inner.min.x
        && outer.min.y <= inner.min.y
        && inner.max.x <= outer.max.x
        && inner.max.y <= outer.max.y
}
