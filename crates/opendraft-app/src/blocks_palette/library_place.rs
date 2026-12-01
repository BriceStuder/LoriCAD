//! Placing a library block chosen in the Blocks palette. The block is
//! settled as LIBINSERT settles it (nothing asked when the drawing has the
//! same block; otherwise add as new, use the drawing's or replace), then
//! placed with the palette's options. The first block placed brings the
//! definition with it, in one undo step; with Repeat placement the next ones
//! are inserts of the block now in the drawing, one undo step each.

use opendraft_commands::{Cancelled, Editor, InsertFromLibrary, LibraryInsertSink};
use opendraft_content::blocks_payload::BlockUuid;
use opendraft_core::block::FieldText;
use opendraft_core::LibraryPlacement;
use opendraft_ui::key;

use super::place::{again, ask_placement, place, units_of, LiveOptions};
use super::recent::{note, RecentBlock};
use crate::attribute_prompt::ask_values;
use crate::defaults::EditorDefaults;
use crate::library_insert_cmd::settle_all;

/// Places library block `id` with the palette's options.
pub fn place_from_library(
    ed: &mut Editor,
    id: BlockUuid,
    live: LiveOptions,
) -> Result<(), Cancelled> {
    let defaults = ed.defaults();
    let found = defaults.library.with(|lib| {
        let (doc, block) = lib.source(id)?;
        Some((doc.clone(), block, doc.block(block)?.clone()))
    });
    let Ok(Some((source, root, def))) = found else {
        ed.say(key!("That block is no longer in the library."));
        return Ok(());
    };
    let clashes = {
        let source = source.clone();
        ed.read(move |doc| doc.block_clashes(&source, root).unwrap_or_default())?
    };
    let choices = settle_all(ed, &source, clashes)?;

    let ratio = units_of(ed, &def)?;
    let Some(placement) = ask_placement(ed, &def, &live, ratio)? else {
        return Ok(());
    };
    let values = ask_values(ed, &def, placement.scale, placement.rotation)?
        .into_iter()
        .map(|r| r.value)
        .collect::<Vec<FieldText>>();
    let placement = LibraryPlacement {
        insertion: placement.at,
        scale_x: placement.scale.0,
        scale_y: placement.scale.1,
        rotation: placement.rotation,
        values: Some(values),
    };
    let sink = LibraryInsertSink::default();
    let action = InsertFromLibrary::new(source, root, choices, placement).reporting(sink.clone());
    let guard = sink.clone();
    let done = ed.transaction("Insert from library", move |tx| {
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
    // Recent is a courtesy: a failure to note it is not worth saying.
    let _ = defaults.library.with(|lib| lib.touch_recent(id));
    note(ed, RecentBlock::Library(id));
    if !again(&live) {
        return Ok(());
    }
    let name = report.block_name.clone();
    match ed.read(move |doc| doc.block_named(&name).cloned())? {
        Some(block) => place(ed, block, live, RecentBlock::Library(id)),
        None => Ok(()),
    }
}
