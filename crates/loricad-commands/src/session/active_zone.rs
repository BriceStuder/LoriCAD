//! The active scale zone, chosen in the view like the space worked in.

use loricad_core::ViewportId;

use super::Session;

impl Session {
    /// Make the scale zone of these viewports the active one, or none with no
    /// viewport. Not an edit: no revision, no history.
    pub fn set_active_zone(&mut self, viewports: Vec<ViewportId>) {
        if self.document().active_zone_viewports() != viewports {
            self.document_mut().set_active_zone(viewports);
        }
    }
}
