//! The palette's "Insert a block from a file": the file the user picked (an
//! `.lcblock`, a DXF or a DWG) is read as one block (see
//! `loricad_content::lcblock::read_file_block`) and placed as a library block
//! is, with the palette's options. A drawing with nothing in model space is not
//! placed: its named blocks are added to the drawing, in one undo step, and the
//! user is told so.

use std::path::Path;

use loricad_commands::{BringBlocks, BringBlocksSink, Cancelled, Editor, Wording};
use loricad_content::lcblock::{read_file_block, FileBlock};
use loricad_core::{BlockId, BlockNameClash, Document};
use loricad_ui::key;

use super::library_place::{place_source, Origin};
use super::LiveOptions;
use crate::library_insert_cmd::settle_all;

/// The kind of file the palette's button asks for.
pub fn file_filter() -> crate::picker::Filter {
    (
        "Block or drawing",
        loricad_content::lcblock::FILE_EXTENSIONS,
    )
}

/// Reads `path` as a block and places it with the palette's options.
pub fn insert_from_file(ed: &mut Editor, path: &Path, live: LiveOptions) -> Result<(), Cancelled> {
    let file = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    match read_file_block(path) {
        Err(why) => {
            ed.say(Wording::new(
                key!("%{file} could not be read: %{why}"),
                &[("file", &file), ("why", &why.to_string())],
            ));
            Ok(())
        }
        Ok(FileBlock::Empty) => {
            ed.say(Wording::new(
                key!("%{file} holds no objects and no blocks: nothing was inserted."),
                &[("file", &file)],
            ));
            Ok(())
        }
        Ok(FileBlock::One { file, warnings }) => {
            for warning in warnings {
                ed.say(warning);
            }
            let root = file.root();
            place_source(ed, file.drawing().clone(), root, live, Origin::File)
        }
        Ok(FileBlock::Blocks {
            drawing,
            roots,
            warnings,
        }) => {
            for warning in warnings {
                ed.say(warning);
            }
            add_blocks(ed, *drawing, roots, &file)
        }
    }
}

/// Adds blocks `roots` of `source` to the drawing, with nothing placed, and
/// says which. Names the drawing already has are settled as for a library
/// block.
fn add_blocks(
    ed: &mut Editor,
    source: Document,
    roots: Vec<BlockId>,
    file: &str,
) -> Result<(), Cancelled> {
    let clashes = {
        let (source, roots) = (source.clone(), roots.clone());
        ed.read(move |doc| clashes_of(doc, &source, &roots))?
    };
    let choices = settle_all(ed, &source, clashes)?;
    let sink = BringBlocksSink::default();
    let action = BringBlocks::new(source, roots, choices).reporting(sink.clone());
    let guard = sink.clone();
    let done = ed.transaction("Add blocks", move |tx| {
        tx.perform(action);
        match guard.lock().map_or(None, |r| r.refused) {
            None => Ok(()),
            Some(_) => Err(Cancelled),
        }
    });
    let report = sink.lock().map(|r| r.clone()).unwrap_or_default();
    if let Some(why) = report.refused {
        ed.say(crate::message_language::because(
            key!("Nothing was inserted: %{why}"),
            why.to_string(),
        ));
        return Ok(());
    }
    done?;
    for warning in &report.warnings {
        ed.say(warning.to_string());
    }
    let blocks = Wording::count(
        report.names.len(),
        key!("its block %{names} was added"),
        key!("its %{count} blocks (%{names}) were added"),
    )
    .part("names", Wording::plain(report.names.join(", ")));
    ed.say(
        Wording::new(
            key!("%{file} has no objects in model space: %{blocks} to the drawing (Drawing tab)."),
            &[("file", file)],
        )
        .part("blocks", blocks),
    );
    Ok(())
}

/// The blocks of `source` under `roots`, at any depth, whose names `doc`
/// has: each once.
fn clashes_of(doc: &Document, source: &Document, roots: &[BlockId]) -> Vec<BlockNameClash> {
    let mut seen = std::collections::HashSet::new();
    roots
        .iter()
        .flat_map(|root| doc.block_clashes(source, *root).unwrap_or_default())
        .filter(|c| seen.insert(c.source))
        .collect()
}
