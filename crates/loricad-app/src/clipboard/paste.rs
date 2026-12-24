//! Bringing a copy into the active drawing.

use std::path::Path;

use loricad_commands::{Cancelled, Editor, PasteDrawing, PointOptions, WarningSink};
use loricad_core::Placement;
use loricad_ui::key;

use super::{images, Clipboard};
use crate::state::AppState;
use crate::text::plural;
use crate::xref_cmd::host_dir;
use crate::xref_defaults::defaults_of;

/// How a paste places what it brings.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Paste {
    /// At a point asked for.
    At,
    /// As one block at a point asked for.
    Block,
    /// Where it was copied from.
    Original,
}

impl AppState {
    /// PASTEORIG: bring the copy in where it was copied from. `own` when that
    /// is this drawing.
    pub(super) fn paste_in_place(&mut self, clip: Clipboard, own: bool) {
        let sheet = self.session().document().active_layout().is_some();
        let (clip, left_out) = clip.fitting(Paste::Original, sheet);
        for why in left_out {
            self.tell(why);
        }
        if clip.count() == 0 {
            return;
        }
        let (folder, form) = (self.xref_host_dir(), self.xref_defaults().path_type);
        let target = self.session().document();
        let clip = clip.with_paths_for(target, folder.as_deref().map(Path::new), form);
        let count = plural(clip.count(), "object");
        let placement = Placement::Loose { dx: 0.0, dy: 0.0 };
        let sink = WarningSink::default();
        let action = PasteDrawing::new("Paste", clip.drawing, placement)
            .from_same_drawing(own)
            .reporting(sink.clone());
        self.interrupt_command();
        let doc = &mut self.docs[self.active];
        let _ = doc.session.transaction("Paste", |tx| {
            images::paste_in(tx, action);
            Ok::<(), ()>(())
        });
        doc.prune_selection();
        self.message = with_warnings(format!("Pasted {count}"), &sink);
    }
}

/// PASTECLIP and PASTEBLOCK: ask where, then bring the drawing in there.
pub(super) fn paste(
    ed: &mut Editor,
    clip: Clipboard,
    how: Paste,
    own: bool,
) -> Result<(), Cancelled> {
    if !clip.drawing.xrefs().is_empty() {
        ed.say(key!("An external reference cannot be copied to another drawing yet; attach it in the target drawing."));
        return Ok(());
    }
    for warning in &clip.warnings {
        ed.say(warning.clone());
    }
    let sheet = ed.read(|doc| doc.active_layout().is_some())?;
    let (clip, left_out) = clip.fitting(how, sheet);
    for why in left_out {
        ed.say(why);
    }
    if clip.count() == 0 {
        return Ok(());
    }
    let (folder, form) = (host_dir(ed), defaults_of(ed).path_type);
    let clip =
        ed.read(move |doc| clip.with_paths_for(doc, folder.as_deref().map(Path::new), form))?;
    let at = if how == Paste::Original {
        clip.base
    } else {
        let shown = clip.clone();
        let options = PointOptions::new("Specify insertion point")
            .ghost_existing(move |at| shown.shifted(at));
        ed.get_point(options)?
    };
    let count = plural(clip.count(), "object");
    let (name, placement) = match how {
        Paste::Block => {
            let name = ed.read(|doc| doc.unused_block_name())?;
            let block = Placement::Block {
                name: name.clone(),
                base: clip.base,
                at,
            };
            (format!("Paste as {name}"), block)
        }
        _ => (
            "Paste".to_owned(),
            Placement::Loose {
                dx: at.x - clip.base.x,
                dy: at.y - clip.base.y,
            },
        ),
    };
    let sink = WarningSink::default();
    let reporting = sink.clone();
    ed.transaction("Paste", move |tx| {
        let action = PasteDrawing::new(name, clip.drawing, placement)
            .from_same_drawing(own)
            .reporting(reporting);
        images::paste_in(tx, action);
        Ok(())
    })?;
    ed.say(with_warnings(format!("Pasted {count}"), &sink));
    Ok(())
}

/// `said` followed by what the paste could not carry over exactly.
fn with_warnings(said: String, sink: &WarningSink) -> String {
    let Ok(warnings) = sink.lock() else {
        return said;
    };
    warnings
        .iter()
        .fold(said, |text, warning| format!("{text}. {warning}"))
}
