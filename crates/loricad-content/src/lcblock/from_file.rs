//! A file the user picked read as a block, for the Blocks palette's "Insert a
//! block from a file": an `.lcblock` is the block it holds; a DXF or a DWG is
//! one block made of its model space, named after the file, with the blocks it
//! holds as the blocks it nests (see `from_drawing`). A drawing with nothing in
//! model space gives its named blocks instead, to be added as they are.

use std::collections::HashSet;
use std::path::Path;

use loricad_core::{BlockId, Document};
use loricad_files::{DxfFormat, FileFormat};

use super::{BlockFile, LcblockError, EXTENSION, MAX_BYTES};

/// The kinds of file read as a block.
pub const FILE_EXTENSIONS: &[&str] = &[EXTENSION, "dxf", "dwg"];

/// What a file read as a block gave.
#[derive(Debug)]
pub enum FileBlock {
    /// One block. `warnings` say what did not come across.
    One {
        file: Box<BlockFile>,
        warnings: Vec<String>,
    },
    /// Model space is empty: the drawing's named blocks that no other one
    /// nests (`roots`, in the drawing's order), each to be added with the
    /// blocks it nests.
    Blocks {
        drawing: Box<Document>,
        roots: Vec<BlockId>,
        warnings: Vec<String>,
    },
    /// Nothing in model space and no named block.
    Empty,
}

/// Reads `path` as a block, by its extension.
pub fn read_file_block(path: &Path) -> Result<FileBlock, LcblockError> {
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if extension == EXTENSION {
        let file = BlockFile::load(path)?;
        return Ok(FileBlock::One {
            file: Box::new(file),
            warnings: Vec::new(),
        });
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let refused = |e: &dyn std::fmt::Display| LcblockError::Refused(e.to_string());
    let (loaded, insbase, marker) = if extension == "dxf" {
        let len = std::fs::metadata(path)
            .map_err(|e| LcblockError::Io(e.to_string()))?
            .len();
        if len > MAX_BYTES as u64 {
            return Err(LcblockError::TooLarge { max: MAX_BYTES });
        }
        let bytes = std::fs::read(path).map_err(|e| LcblockError::Io(e.to_string()))?;
        let loaded = DxfFormat.read(&bytes).map_err(|e| refused(&e))?;
        let header = loricad_files::block_header(&bytes);
        (loaded, header.insbase, header.marker)
    } else {
        let loaded = loricad_files::load(path).map_err(|e| refused(&e))?;
        let base = loaded.document.insert_base();
        (loaded, base, None)
    };
    let in_model = loaded.document.objects().iter().any(|o| o.layout.is_none());
    if !in_model {
        let roots = roots(&loaded.document);
        if roots.is_empty() {
            return Ok(FileBlock::Empty);
        }
        return Ok(FileBlock::Blocks {
            drawing: Box::new(loaded.document),
            roots,
            warnings: loaded.warnings,
        });
    }
    let read = BlockFile::from_drawing(
        loaded.document,
        loaded.warnings,
        insbase,
        marker.as_deref(),
        &stem,
    )?;
    match read {
        Some((file, warnings)) => Ok(FileBlock::One {
            file: Box::new(file),
            warnings,
        }),
        None => Ok(FileBlock::Empty),
    }
}

/// The named blocks of `doc` that no other named block nests: not the
/// anonymous ones a drawing makes for itself (`*U1`, `*D3`...), nor the
/// blocks of external references.
pub fn roots(doc: &Document) -> Vec<BlockId> {
    let named: Vec<_> = doc
        .blocks()
        .iter()
        .filter(|b| !b.name.starts_with('*') && doc.xref(b.id).is_none())
        .collect();
    let nested: HashSet<BlockId> = named.iter().flat_map(|b| b.nested_blocks()).collect();
    named
        .iter()
        .map(|b| b.id)
        .filter(|id| !nested.contains(id))
        .collect()
}
