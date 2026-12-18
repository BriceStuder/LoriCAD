//! ARRAYEDIT's Replace item option: other objects take the place of the
//! objects an array copies, in every item. They are lined up by a base point
//! with the point the array is arrayed from, the old objects are erased when
//! the array is laid out, and items changed one by one stay as they were.

use loricad_commands::{Cancelled, Editor, Options, PointOptions};
use loricad_core::{ArrayRecord, EntityId, Point};
use loricad_ui::key;

use crate::array_make::{read_source, Replacement, Source};

/// Ask for the replacement objects and their base point. The source that
/// results holds them, lined up; `editing` is given them as sources and the
/// array's point as its base point. The old source comes back when nothing
/// is chosen.
pub(crate) fn replace_item(
    ed: &Editor,
    source: Source,
    editing: &mut Option<ArrayRecord>,
) -> Result<Source, Cancelled> {
    let Some(record) = editing.as_mut() else {
        return Ok(source);
    };
    let ids = ed.ask_selection(Options::new(key!("Select replacement objects")))?;
    // Objects of an array are not taken: they are in one already.
    let ids = ed.read(move |doc| {
        let free = |id: &EntityId| doc.array_holding(*id).is_none();
        ids.into_iter().filter(free).collect::<Vec<_>>()
    })?;
    let Some(chosen) = read_source(ed, ids)? else {
        ed.say(key!("There are no objects to replace them with."));
        return Ok(source);
    };
    let base = ed.get_point(PointOptions::new(key!(
        "Specify base point of replacement objects"
    )))?;
    let anchor = record.base.unwrap_or_else(|| source.center());
    let (dx, dy) = (anchor.x - base.x, anchor.y - base.y);
    let old = match &source.replaces {
        Some(r) => r.old.clone(),
        None => source.ids.clone(),
    };
    let next = chosen.shifted(Replacement { old, dx, dy });
    record.sources = next.ids.clone();
    record.base = Some(Point::new(anchor.x, anchor.y));
    Ok(next)
}
