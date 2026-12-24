//! A plugin's own blocks: the `.lcblock` files in the folder its manifest
//! names (`[content] blocks`), one block a file, named after the block. An
//! insert a plugin command adds may name one the drawing does not have yet;
//! the block is read when the command asks for it and brought into the
//! drawing (with the blocks it nests and the layers and styles it uses) in
//! the command's undo step, as a library block is. The drawing's own block of
//! a name always wins, so a drawing keeps the block it has when the plugin
//! ships a newer one, and a nested block whose name the drawing has is the
//! drawing's.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use loricad_api::write::{NewGeometry, Operation};
use loricad_api::{ApiError, ErrorCode};
use loricad_commands::{BringBlocks, BringBlocksSink, Cancelled, Editor, Transaction};
use loricad_content::lcblock::{BlockFile, EXTENSION};
use loricad_core::{BlockClash, BlockDef, BlockId, Document};

/// The block an operation's new entity inserts, if it is an insert.
pub(super) fn named_in(op: &Operation) -> Option<&str> {
    let entity = match op {
        Operation::Add { entity, .. } | Operation::Replace { entity, .. } => entity,
        Operation::Patch { .. } | Operation::Delete { .. } => return None,
    };
    match &entity.geometry {
        NewGeometry::Insert { block, .. } => Some(block.as_str()),
        _ => None,
    }
}

/// A block read from the plugin's folder.
struct Found {
    source: Document,
    root: BlockId,
    def: Arc<BlockDef>,
}

/// The plugin's blocks a command has asked for, by name in lower case.
#[derive(Default)]
pub(super) struct PluginBlocks {
    folder: Option<PathBuf>,
    found: Vec<(String, Found)>,
}

fn cancelled() -> ApiError {
    ApiError::new(ErrorCode::Cancelled, "The user cancelled the command.")
}

impl PluginBlocks {
    pub(super) fn new(folder: Option<PathBuf>) -> Self {
        Self {
            folder,
            found: Vec::new(),
        }
    }

    /// Read the plugin's blocks that `names` name and the drawing does not
    /// have. Returns the definitions read so far, to check inserts against.
    pub(super) fn prepare<'a>(
        &mut self,
        ed: &Editor,
        names: impl Iterator<Item = &'a str>,
    ) -> Result<HashMap<String, Arc<BlockDef>>, ApiError> {
        let wanted: Vec<String> = names
            .map(|n| n.trim().to_lowercase())
            .filter(|n| !self.found.iter().any(|(have, _)| have == n))
            .collect();
        if !wanted.is_empty() {
            let asked = wanted.clone();
            let missing: Vec<String> = ed
                .read(move |doc| {
                    asked
                        .into_iter()
                        .filter(|n| doc.block_named(n).is_none())
                        .collect()
                })
                .map_err(|Cancelled| cancelled())?;
            for name in missing {
                if self.found.iter().any(|(have, _)| *have == name) {
                    continue;
                }
                let found = self.read(&name)?;
                self.found.push((name, found));
            }
        }
        Ok(self
            .found
            .iter()
            .map(|(name, f)| (name.clone(), Arc::clone(&f.def)))
            .collect())
    }

    fn read(&self, name: &str) -> Result<Found, ApiError> {
        let missing = || {
            ApiError::new(
                ErrorCode::EntityNotFound,
                format!("Neither the drawing nor the plugin has a block named {name:?}."),
            )
            .detail("block", name)
        };
        let folder = self.folder.as_deref().ok_or_else(missing)?;
        let path = file_for(folder, name).ok_or_else(missing)?;
        let file = BlockFile::load(&path).map_err(|e| {
            ApiError::new(
                ErrorCode::OperationFailed,
                format!("The plugin's block {name:?} cannot be read: {e}"),
            )
        })?;
        if !file.name().eq_ignore_ascii_case(name) {
            return Err(ApiError::new(
                ErrorCode::OperationFailed,
                format!(
                    "The plugin's file for block {name:?} holds block {:?}: a block file must be named after its block.",
                    file.name()
                ),
            ));
        }
        let def = file
            .drawing()
            .block(file.root())
            .cloned()
            .ok_or_else(missing)?;
        Ok(Found {
            source: file.drawing().clone(),
            root: file.root(),
            def,
        })
    }

    /// Bring the blocks read into the drawing, each unless the drawing has
    /// one of its name by now. Part of the command's transaction.
    pub(super) fn bring(self, tx: &mut Transaction) -> Result<(), ApiError> {
        for (name, found) in self.found {
            if tx.document().block_named(&name).is_some() {
                continue;
            }
            let choices: HashMap<BlockId, BlockClash> = tx
                .document()
                .block_clashes(&found.source, found.root)
                .unwrap_or_default()
                .into_iter()
                .map(|clash| (clash.source, BlockClash::UseExisting))
                .collect();
            let sink = BringBlocksSink::default();
            let action = BringBlocks::new(found.source, vec![found.root], choices);
            tx.perform(action.reporting(sink.clone()));
            if let Some(why) = sink.lock().ok().and_then(|r| r.refused) {
                return Err(ApiError::new(
                    ErrorCode::OperationFailed,
                    format!("The plugin's block {name:?} cannot be added: {why}"),
                ));
            }
        }
        Ok(())
    }
}

/// The `.lcblock` file for `name` in `folder`, its case ignored: `name` must
/// be a plain file name.
fn file_for(folder: &Path, name: &str) -> Option<PathBuf> {
    let plain = !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']);
    if !plain {
        return None;
    }
    let wanted = format!("{name}.{EXTENSION}");
    std::fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(&wanted))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_file_is_found_by_name_case_ignored_and_only_by_a_plain_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Valve.lcblock"), "x").unwrap();
        assert!(file_for(dir.path(), "VALVE").is_some());
        assert!(file_for(dir.path(), "gate").is_none());
        for bad in ["", "../Valve", "a/b", ".hidden", "c:x"] {
            assert!(file_for(dir.path(), bad).is_none(), "{bad}");
        }
    }
}
