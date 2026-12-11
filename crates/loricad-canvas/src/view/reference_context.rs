//! The part of the host drawing visible during REFEDIT.

use super::*;

pub(crate) struct ReferenceContext {
    pub document: Arc<Document>,
    pub insert: EntityId,
}

impl ReferenceContext {
    pub fn nearby(
        &self,
        bounds: loricad_core::Bounds,
    ) -> impl Iterator<Item = &loricad_core::Object> {
        self.document
            .visible_here_in_rect(bounds)
            .into_iter()
            .filter(|object| object.id != self.insert)
    }
}

impl View {
    /// The original drawing stays available to paint and snap, outside the
    /// document used by selection, commands and undo.
    pub fn set_reference_context(
        &mut self,
        document: Arc<Document>,
        insert: EntityId,
        token: (u64, u64),
    ) {
        let mut view = View::default();
        view.set_document_token(Some(token));
        view.point_style = document.point_style();
        self.reference_painter = Some(Box::new(view));
        self.reference_context = Some(Arc::new(ReferenceContext { document, insert }));
    }

    pub(super) fn paint_reference_context(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        style: &CanvasStyle,
    ) {
        let (Some(context), Some(view)) = (&self.reference_context, &mut self.reference_painter)
        else {
            return;
        };
        view.camera = self.camera;
        view.lineweights = self.lineweights;
        let bounds = self.camera.visible_world(rect);
        let mut faded = painter.clone();
        faded.multiply_opacity(0.35);
        let selection = BTreeSet::new();
        for object in context.nearby(bounds) {
            view.paint_object(
                &faded,
                rect,
                style,
                &context.document,
                object,
                context.document.active_frozen(),
                &selection,
                None,
            );
        }
    }
}
