//! The drawing was saved in another folder: its saved reference paths follow.

use loricad_core::PathMove;

use crate::{Changes, Session};

impl Session {
    /// Pass every saved reference path, in the drawing and in what undo and
    /// redo bring back, through `moved`. Part of saving the drawing: no undo
    /// step, and the drawing is as modified as it was. The revision moves
    /// when a path of the drawing changed, so that a read planned with the
    /// old one is planned again.
    pub fn move_reference_paths(&mut self, moved: &PathMove) {
        self.history.move_reference_paths(moved);
        let affected = self.document.reference_paths().any(|p| moved(p).is_some());
        if !affected {
            return;
        }
        self.document_mut().move_reference_paths(moved);
        self.revision += 1;
        self.dirty.merge(Changes::xrefs().dirty());
        self.dirty.merge(Changes::rasters().dirty());
        self.debug_check();
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Document, RasterImageDef, RasterImageDefId, RasterResolutionUnits};

    use super::*;
    use crate::SetRasterDefinitions;

    fn scan(path: &str) -> Vec<RasterImageDef> {
        vec![RasterImageDef {
            id: RasterImageDefId(1),
            name: "scan".to_owned(),
            path: path.to_owned(),
            size_px: (10, 10),
            pixel_size: (1.0, 1.0),
            loaded: true,
            resolution_units: RasterResolutionUnits::None,
        }]
    }

    fn path(session: &Session) -> &str {
        &session.document().raster_defs()[0].path
    }

    #[test]
    fn undo_and_redo_never_bring_back_a_path_from_the_old_folder() {
        let mut session = Session::with_document(Document::default());
        session.perform(SetRasterDefinitions::new(scan("a.png"), 2));
        session.perform(SetRasterDefinitions::new(scan("b.png"), 2));
        session.perform(SetRasterDefinitions::new(scan("c.png"), 2));
        session.undo();
        session.mark_saved();
        let (position, revision) = (session.history().position(), session.revision());

        session.move_reference_paths(&|p| Some(format!("../old/{p}")));

        assert_eq!(path(&session), "../old/b.png");
        assert_eq!(session.history().position(), position, "no undo step");
        assert!(!session.is_modified());
        assert!(session.revision() > revision);
        session.redo();
        assert_eq!(path(&session), "../old/c.png");
        session.undo();
        session.undo();
        assert_eq!(path(&session), "../old/a.png");
    }

    #[test]
    fn nothing_moves_when_no_path_changes() {
        let mut session = Session::with_document(Document::default());
        session.perform(SetRasterDefinitions::new(scan("a.png"), 2));
        let revision = session.revision();
        session.move_reference_paths(&|_| None);
        assert_eq!(path(&session), "a.png");
        assert_eq!(session.revision(), revision);
    }
}
