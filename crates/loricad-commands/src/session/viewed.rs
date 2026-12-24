//! A viewport panned or zoomed: stored in the drawing without an undo step.

use loricad_core::{dirty::Dirty, Entity, Viewport, ViewportId};

use crate::Session;

impl Session {
    /// Store layouts changed by panning or zooming a viewport. The drawing
    /// differs afterwards (the revision moves) but, like AutoCAD's zoom, it is
    /// not an undo step. A viewport zoomed off its scale remembers it, for the
    /// annotations sized at it.
    pub fn store_viewport_view(&mut self, id: ViewportId, viewport: Viewport) {
        let viewport = match self.document.viewport(id) {
            Some(before) => viewport.zoomed_from(before),
            None => viewport,
        };
        let entity = Entity::Viewport(Box::new(viewport));
        self.document_mut().replace(id, entity);
        self.revision += 1;
        self.dirty.merge(Dirty::everything());
    }
}
