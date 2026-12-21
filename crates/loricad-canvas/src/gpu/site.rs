//! What one place the drawing is drawn in (the model tab, a viewport of a
//! layout, a layout's sheet) keeps of its own on the GPU (step 7 of "Plan:
//! GPU drawing"): its uniform, so that two viewports drawn in the same frame
//! each have their own camera; the selection's marks; and its curves
//! flattened for its own zoom. The scene it draws may be shared with the
//! other places that show the same space and layers (`built.rs`).

use std::collections::BTreeSet;
use std::sync::Arc;

use loricad_core::{Bounds, Document, EntityId};

use super::built::Shown;
use super::detail::{Detail, Finer};
use super::lines::{Pipeline, ViewBinding};
use super::marks::{self, Marks};
use super::Gpu;

pub(crate) struct Site {
    /// The scene it was made for.
    of: Arc<Shown>,
    /// Its uniform and the selection's marks.
    binding: Arc<ViewBinding>,
    /// The selection the marks were written for (its hash), and what of it
    /// is painted live.
    marked: Option<(u64, Marks)>,
    /// The scene's curves flattened again for its zoom (`detail.rs`).
    detail: Detail,
    /// The pass it was last drawn in, so one no longer drawn is let go.
    pub used: u64,
}

impl Site {
    /// A place drawing `shown`.
    pub fn new(gpu: &Gpu, pipeline: &Pipeline, shown: &Arc<Shown>) -> Self {
        Site {
            of: Arc::clone(shown),
            binding: Arc::new(pipeline.view_binding(&gpu.render.device, shown.rows)),
            marked: None,
            detail: Detail::default(),
            used: 0,
        }
    }

    /// Whether it was made for `shown`.
    pub fn shows(&self, shown: &Arc<Shown>) -> bool {
        Arc::ptr_eq(&self.of, shown)
    }

    pub fn binding(&self) -> Arc<ViewBinding> {
        Arc::clone(&self.binding)
    }

    /// Mark `selection` (of hash `hash`) when it differs from the one
    /// marked: what of it the GPU highlights, and the rest, painted live.
    pub fn mark(&mut self, gpu: &Gpu, (hash, selection): (u64, &BTreeSet<EntityId>)) {
        let current = matches!(&self.marked, Some((h, _)) if *h == hash);
        if !current {
            let made = marks::marks(&self.of.scene.owners, selection, self.binding.rows());
            self.binding.mark(&gpu.render.queue, &made.bits);
            self.marked = Some((hash, made));
        }
    }

    /// The selection as last marked.
    pub fn marks(&self) -> &Marks {
        self.marked.as_ref().map_or(&NO_MARKS, |(_, m)| m)
    }

    /// The scene's curves flattened for a camera of `zoom` showing
    /// `visible`, if they are to be drawn in place of the scene's own.
    pub fn finer(
        &mut self,
        gpu: &Gpu,
        ctx: &egui::Context,
        (document, shared): (&Document, Option<Arc<Document>>),
        zoom: f64,
        visible: &Bounds,
    ) -> Option<Finer> {
        let from = (&self.of.scene, document, shared);
        self.detail.update(gpu, ctx, from, zoom, visible)
    }
}

static NO_MARKS: Marks = Marks {
    bits: Vec::new(),
    any: false,
    live: BTreeSet::new(),
};
