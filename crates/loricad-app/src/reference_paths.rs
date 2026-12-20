//! The saved paths of a drawing's external references and pictures when the
//! drawing is written in another folder (Save As, an export): the relative
//! ones are written anew, so that they still lead to the same files. Nothing
//! is asked; a line says how many changed.

use std::path::Path;

use loricad_commands::Wording;
use loricad_core::Document;
use loricad_files::MovedHost;
use loricad_ui::key;

use crate::state::Doc;

/// Paths changed in the copy that was written.
#[derive(Debug)]
pub(crate) struct MovedPaths {
    host: MovedHost,
    /// What to say once the file is written.
    pub(crate) notes: Vec<Wording>,
}

/// Change the paths in `copy`, about to be written in another folder. For the
/// worker: it looks for the files of the references.
pub(crate) fn move_copy(host: Option<MovedHost>, copy: &mut Document) -> Option<MovedPaths> {
    let mut host = host?;
    host.look(copy);
    let changed: Vec<String> = copy
        .reference_paths()
        .filter_map(|p| host.path(p))
        .collect();
    let full = changed.iter().filter(|p| Path::new(p).is_absolute());
    let full = full.count();
    let mut notes = Vec::new();
    if !changed.is_empty() {
        copy.move_reference_paths(&|p| host.path(p));
        notes.push(Wording::count(
            changed.len(),
            key!("%{count} reference path was updated for the new folder."),
            key!("%{count} reference paths were updated for the new folder."),
        ));
    }
    if full > 0 {
        notes.push(Wording::count(
            full,
            key!("%{count} reference is now saved with its full path: its file shares no folder with the drawing."),
            key!("%{count} references are now saved with their full paths: their files share no folder with the drawing."),
        ));
    }
    Some(MovedPaths { host, notes })
}

impl Doc {
    /// The move its relative paths go through when it is written to `path`,
    /// or `None` when it stays in its folder or never had one.
    pub(crate) fn moved_to(&self, path: &Path) -> Option<MovedHost> {
        MovedHost::between(self.references_from()?, path)
    }

    /// The drawing is now in its new folder: change its paths, and those that
    /// undo would bring back, in the Block Editor's drawing too.
    pub(crate) fn follow_move(&mut self, moved: &MovedPaths) {
        let path = |saved: &str| moved.host.path(saved);
        self.drawing_mut().move_reference_paths(&path);
        if self.block_edit.is_some() {
            self.session.move_reference_paths(&path);
        }
    }
}

#[cfg(test)]
#[path = "reference_paths_tests.rs"]
mod tests;
