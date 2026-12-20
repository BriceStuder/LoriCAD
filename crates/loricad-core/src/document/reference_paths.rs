//! The paths a drawing saves for the files it references: its external
//! references and its pictures.

use std::path::Path;

use super::Document;
use crate::{RasterImageDef, XrefDef, XrefPathType};

/// What a saved path becomes when the drawing moves to another folder, or
/// `None` when it stays as it is.
pub type PathMove<'a> = dyn Fn(&str) -> Option<String> + 'a;

impl XrefDef {
    /// Pass the saved path through `moved`, and keep its form true to it.
    pub fn move_path(&mut self, moved: &PathMove) {
        let Some(path) = moved(&self.path) else {
            return;
        };
        let bare = !path.contains(['/', '\\']);
        self.path_type = if Path::new(&path).is_absolute() {
            XrefPathType::Full
        } else if bare && self.path_type == XrefPathType::NoPath {
            XrefPathType::NoPath
        } else {
            XrefPathType::Relative
        };
        self.path = path;
    }
}

impl RasterImageDef {
    /// Pass the saved path through `moved`.
    pub fn move_path(&mut self, moved: &PathMove) {
        if let Some(path) = moved(&self.path) {
            self.path = path;
        }
    }
}

impl Document {
    /// The saved paths of the external references, then of the pictures. A
    /// file used twice is there twice.
    pub fn reference_paths(&self) -> impl Iterator<Item = &str> {
        let xrefs = self.xrefs.iter().map(|x| x.path.as_str());
        xrefs.chain(self.raster_defs.iter().map(|d| d.path.as_str()))
    }

    /// Pass every saved path through `moved`. Not an edit by itself: the
    /// session moves what undo keeps at the same time.
    pub fn move_reference_paths(&mut self, moved: &PathMove) {
        for xref in &mut self.xrefs {
            xref.move_path(moved);
        }
        for def in &mut self.raster_defs {
            def.move_path(moved);
        }
    }
}
