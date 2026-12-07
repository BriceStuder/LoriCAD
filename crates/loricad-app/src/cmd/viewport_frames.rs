//! Viewports picked on a layout's sheet, for the commands that edit them
//! along with objects: MOVE, COPY, ERASE and the corner grips
//! (`viewport_grip_cmd.rs`); STRETCH finds them itself. The app keeps the
//! picks and hands them to the running command through its `Context`
//! (`ViewportPicks`, see `viewport_edit.rs`), so a command reads what was
//! picked when it started or when it last got a selection. A clipped
//! viewport is only erased: moved, copied or stretched alone, it would leave
//! its outline behind, so MOVE, COPY, STRETCH and the grips leave it out.

use std::sync::Mutex;

use loricad_commands::{Cancelled, Editor, Options, SetLayouts, Transaction};
use loricad_core::{Document, Entity, EntityId, Layout, LayoutId, Viewport, ViewportId};
use loricad_ui::key;

/// The viewports picked on a sheet, as last handed to the command.
#[derive(Default)]
pub(crate) struct ViewportPicks(Mutex<Option<(LayoutId, Vec<ViewportId>)>>);

impl ViewportPicks {
    pub(crate) fn set(&self, picks: Option<(LayoutId, Vec<ViewportId>)>) {
        if let Ok(mut held) = self.0.lock() {
            *held = picks;
        }
    }

    fn get(&self) -> Option<(LayoutId, Vec<ViewportId>)> {
        self.0.lock().ok().and_then(|held| held.clone())
    }
}

/// Picked viewports as they were read, to move, copy or erase.
#[derive(Clone)]
pub(crate) struct Frames {
    layout: LayoutId,
    viewports: Vec<Viewport>,
}

/// The objects and viewports a command edits.
pub(crate) struct Picked {
    pub ids: Vec<EntityId>,
    pub frames: Option<Frames>,
}

impl Picked {
    /// How many things were picked, a viewport counting as one object.
    pub fn count(&self) -> usize {
        self.ids.len() + self.frames.as_ref().map_or(0, |f| f.viewports.len())
    }
}

/// The viewports picked when the command last got its selection; with
/// `movable`, the clipped ones left out.
fn picked_frames(ed: &Editor, movable: bool) -> Result<Option<Frames>, Cancelled> {
    let Some((layout, ids)) = ed.context().get::<ViewportPicks>().and_then(|p| p.get()) else {
        return Ok(None);
    };
    ed.read(move |doc| {
        let sheet = doc.layout(layout)?;
        let viewports: Vec<Viewport> = ids
            .iter()
            .filter_map(|id| sheet.viewport(*id).filter(|v| v.is_valid()).cloned())
            .filter(|v| !movable || v.clip.is_none())
            .collect();
        (!viewports.is_empty()).then_some(Frames { layout, viewports })
    })
}

/// The objects and viewports picked before the command, or else those the
/// user selects (Enter with nothing picked asks again; Esc cancels). With
/// `movable` (MOVE, COPY), clipped viewports are left out.
pub(crate) fn pick_or_select(
    ed: &mut Editor,
    message: &str,
    movable: bool,
) -> Result<Picked, Cancelled> {
    let frames = picked_frames(ed, movable)?;
    if !ed.pickset().is_empty() || frames.is_some() {
        let ids = ed.pickset().to_vec();
        return Ok(Picked { ids, frames });
    }
    loop {
        let ids = ed.ask_selection(Options::<()>::new(message).allow_empty())?;
        let frames = picked_frames(ed, movable)?;
        if !ids.is_empty() || frames.is_some() {
            return Ok(Picked { ids, frames });
        }
        ed.say(key!("Select objects first."));
    }
}

/// The picked frames' outlines moved by (`dx`, `dy`), to preview a move.
pub(crate) fn outlines(frames: &Option<Frames>, dx: f64, dy: f64) -> Vec<Entity> {
    let Some(frames) = frames else {
        return Vec::new();
    };
    frames
        .viewports
        .iter()
        .map(|v| outline(&v.moved_by(dx, dy)))
        .collect()
}

/// A viewport's window as a rectangle, for previews.
pub(crate) fn outline(vp: &Viewport) -> Entity {
    let b = vp.paper_bounds();
    Entity::Rectangle {
        min: b.min,
        max: b.max,
    }
}

/// The layouts with the sheet `layout`'s viewports edited by `edit`, or
/// `None` when the sheet is gone.
fn edited(
    doc: &Document,
    layout: LayoutId,
    edit: impl FnOnce(&mut Layout, &Document),
) -> Option<Vec<Layout>> {
    let mut layouts = doc.layouts().to_vec();
    let sheet = layouts.iter_mut().find(|l| l.id == layout)?;
    edit(sheet, doc);
    Some(layouts)
}

impl Frames {
    /// Record the picked viewports moved by (`dx`, `dy`), views and all.
    pub fn record_move(&self, tx: &mut Transaction<'_>, name: &str, dx: f64, dy: f64) {
        let ids: Vec<ViewportId> = self.viewports.iter().map(|v| v.id).collect();
        let layouts = edited(tx.document(), self.layout, |sheet, _| {
            for vp in sheet.viewports.iter_mut().filter(|v| ids.contains(&v.id)) {
                *vp = vp.moved_by(dx, dy);
            }
        });
        if let Some(layouts) = layouts {
            tx.perform(SetLayouts::new(name, layouts));
        }
    }

    /// Record copies of the picked viewports moved by (`dx`, `dy`), on top
    /// of the others.
    pub fn record_copy(&self, tx: &mut Transaction<'_>, name: &str, dx: f64, dy: f64) {
        let originals = self.viewports.clone();
        let layouts = edited(tx.document(), self.layout, |sheet, doc| {
            let (_, mut next) = doc.next_layout_ids();
            for vp in &originals {
                sheet.viewports.push(vp.copied(ViewportId(next), dx, dy));
                next += 1;
            }
        });
        if let Some(layouts) = layouts {
            tx.perform(SetLayouts::new(name, layouts));
        }
    }

    /// Record the picked viewports taken off their sheet, a clipped one
    /// with its outline, as in AutoCAD (erasing the outline erases the
    /// viewport the other way: `loricad_commands`' `viewport_outlines`).
    pub fn record_erase(&self, tx: &mut Transaction<'_>, name: &str) {
        let ids: Vec<ViewportId> = self.viewports.iter().map(|v| v.id).collect();
        let doc = tx.document();
        let outlines: Vec<EntityId> = (self.viewports.iter())
            .filter_map(|v| v.clip)
            .filter(|id| {
                doc.object(*id)
                    .is_some_and(|o| o.layout == Some(self.layout))
            })
            .collect();
        let layouts = edited(doc, self.layout, |sheet, _| {
            sheet.viewports.retain(|v| !ids.contains(&v.id));
        });
        if let Some(layouts) = layouts {
            tx.perform(SetLayouts::new(name, layouts));
        }
        if !outlines.is_empty() {
            tx.remove(outlines);
        }
    }
}

/// Record a whole pick moved by (`dx`, `dy`): objects and viewports.
pub(crate) fn record_move(tx: &mut Transaction<'_>, picked: &Picked, dx: f64, dy: f64) {
    for id in &picked.ids {
        tx.modify(*id, |e| e.translated(dx, dy));
    }
    if let Some(frames) = &picked.frames {
        frames.record_move(tx, "Move", dx, dy);
    }
}

/// Record `vp` in place of the viewport of the same id on sheet `layout`.
pub(crate) fn record_viewport(
    tx: &mut Transaction<'_>,
    name: &str,
    layout: LayoutId,
    vp: Viewport,
) {
    let layouts = edited(tx.document(), layout, |sheet, _| {
        if let Some(old) = sheet.viewports.iter_mut().find(|v| v.id == vp.id) {
            *old = vp;
        }
    });
    if let Some(layouts) = layouts {
        tx.perform(SetLayouts::new(name, layouts));
    }
}

/// The picked viewports that may move, read for a command that did not ask
/// for them (the corner grips).
pub(crate) fn picked(ed: &Editor) -> Result<Picked, Cancelled> {
    Ok(Picked {
        ids: ed.pickset().to_vec(),
        frames: picked_frames(ed, true)?,
    })
}
