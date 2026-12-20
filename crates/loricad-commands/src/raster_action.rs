//! Undoable changes to the image-definition table and the raster display
//! settings.

use loricad_core::{Document, PathMove, RasterImageDef, RasterSettings};

use crate::{Action, Changes};

/// Replace the image-definition table (attach, detach, path and reload).
/// Applying and reverting both swap, so each leaves the other state ready.
pub struct SetRasterDefinitions {
    defs: Vec<RasterImageDef>,
    next: u64,
}

impl SetRasterDefinitions {
    pub fn new(defs: Vec<RasterImageDef>, next: u64) -> Self {
        Self { defs, next }
    }

    fn swap(&mut self, doc: &mut Document) {
        let current_defs = doc.raster_defs().to_vec();
        let current_next = doc.next_raster_def_id();
        let desired_defs = std::mem::replace(&mut self.defs, current_defs);
        let desired_next = std::mem::replace(&mut self.next, current_next);
        doc.replace_raster_defs(desired_defs, desired_next);
    }
}

impl Action for SetRasterDefinitions {
    fn apply(&mut self, doc: &mut Document) {
        self.swap(doc);
    }

    fn revert(&mut self, doc: &mut Document) {
        self.swap(doc);
    }

    fn name(&self) -> String {
        "Change image definitions".to_owned()
    }

    fn changes(&self) -> Changes {
        Changes::rasters()
    }

    fn move_reference_paths(&mut self, moved: &PathMove) {
        for def in &mut self.defs {
            def.move_path(moved);
        }
    }
}

/// Replace the drawing's raster display settings (`IMAGEFRAME`, quality and
/// insertion units).
pub struct SetRasterSettings {
    settings: RasterSettings,
}

impl SetRasterSettings {
    pub fn new(settings: RasterSettings) -> Self {
        Self { settings }
    }

    fn swap(&mut self, doc: &mut Document) {
        self.settings = doc.set_raster_settings(self.settings);
    }
}

impl Action for SetRasterSettings {
    fn apply(&mut self, doc: &mut Document) {
        self.swap(doc);
    }

    fn revert(&mut self, doc: &mut Document) {
        self.swap(doc);
    }

    fn name(&self) -> String {
        "Raster display settings".to_owned()
    }

    fn changes(&self) -> Changes {
        Changes::rasters()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::{ImageFrameMode, RasterImageDefId, RasterResolutionUnits};

    fn def(id: u64, name: &str) -> RasterImageDef {
        RasterImageDef {
            id: RasterImageDefId(id),
            name: name.to_owned(),
            path: "scan.png".to_owned(),
            size_px: (10, 20),
            pixel_size: (1.0, 1.0),
            loaded: true,
            resolution_units: RasterResolutionUnits::None,
        }
    }

    #[test]
    fn definitions_change_and_come_back_exactly() {
        let mut doc = Document::default();
        let before = doc.clone();
        let mut action = SetRasterDefinitions::new(vec![def(1, "scan")], 2);
        action.apply(&mut doc);
        assert_eq!(doc.raster_defs().len(), 1);
        assert_eq!(doc.next_raster_def_id(), 2);
        assert_eq!(doc.validate(), Ok(()));
        action.revert(&mut doc);
        assert_eq!(doc.raster_defs().len(), 0);
        assert_eq!(doc.next_raster_def_id(), 1);
        assert_eq!(doc, before);
        action.apply(&mut doc);
        assert_eq!(doc.raster_defs().len(), 1);
        assert_eq!(doc.next_raster_def_id(), 2);
        assert_eq!(action.changes(), Changes::rasters());
    }

    #[test]
    fn settings_change_and_come_back_exactly() {
        let mut doc = Document::default();
        let before = doc.clone();
        let mut changed = doc.raster_settings();
        changed.frame = ImageFrameMode::Hidden;
        let mut action = SetRasterSettings::new(changed);
        action.apply(&mut doc);
        assert_eq!(doc.raster_settings().frame, ImageFrameMode::Hidden);
        action.revert(&mut doc);
        assert_eq!(doc, before);
        assert_eq!(action.changes(), Changes::rasters());
    }
}
