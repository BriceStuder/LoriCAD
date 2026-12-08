//! Viewports picked on a layout's sheet, for the commands that edit them
//! along with objects: MOVE, COPY, ERASE and the corner grips
//! (`viewport_grip_cmd.rs`); STRETCH finds them itself. The app keeps the
//! picks and hands them to the running command through its `Context`
//! (`ViewportPicks`, see `viewport_edit.rs`), so a command reads what was
//! picked when it started or when it last got a selection. A clipped
//! viewport and its outline are one window to the user: picking either
//! picks both, and the frames carry the outline, so MOVE and COPY take it
//! along with the viewport and its view (the outline is then left out of
//! the objects the command moves itself). Reshaping the outline is
//! `loricad_commands`' `viewport_outlines`.

use std::sync::Mutex;

use loricad_commands::{AddCopies, Cancelled, Editor, Options, SetLayouts, Transaction};
use loricad_core::{Document, Entity, EntityId, Layout, LayoutId, Object, Viewport, ViewportId};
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
    /// The outlines of the clipped ones that lie on the sheet.
    outlines: Vec<Object>,
}

/// The objects and viewports a command edits.
pub(crate) struct Picked {
    pub ids: Vec<EntityId>,
    pub frames: Option<Frames>,
}

impl Picked {
    /// How many things were picked, a viewport (with its outline) counting
    /// as one object.
    pub fn count(&self) -> usize {
        self.ids.len() + self.frames.as_ref().map_or(0, |f| f.viewports.len())
    }
}

/// The viewports of sheet `layout` in `ids`, with those `pickset` holds
/// the outline of; `None` when there are none.
fn frames_of(
    doc: &Document,
    layout: LayoutId,
    ids: &[ViewportId],
    pickset: &[EntityId],
) -> Option<Frames> {
    let sheet = doc.layout(layout)?;
    let viewports: Vec<Viewport> = (sheet.viewports.iter())
        .filter(|v| v.is_valid())
        .filter(|v| ids.contains(&v.id) || v.clip.is_some_and(|c| pickset.contains(&c)))
        .cloned()
        .collect();
    let outlines = (viewports.iter())
        .filter_map(|v| doc.object(v.clip?))
        .filter(|o| o.layout == Some(layout))
        .cloned()
        .collect();
    (!viewports.is_empty()).then_some(Frames {
        layout,
        viewports,
        outlines,
    })
}

/// The objects and viewports picked: the viewports picked when the command
/// last got its selection and those whose outline is among `ids`; the
/// outlines are left out of the objects, the frames carrying them.
fn picked_with(ed: &Editor, ids: Vec<EntityId>) -> Result<Picked, Cancelled> {
    let picks = ed.context().get::<ViewportPicks>().and_then(|p| p.get());
    ed.read(move |doc| {
        let (layout, viewports) = match picks {
            Some((layout, viewports)) => (Some(layout), viewports),
            None => (doc.active_layout(), Vec::new()),
        };
        let frames = layout.and_then(|l| frames_of(doc, l, &viewports, &ids));
        let ids = match &frames {
            Some(f) => ids.into_iter().filter(|id| !f.holds(*id)).collect(),
            None => ids,
        };
        Picked { ids, frames }
    })
}

/// The objects and viewports picked before the command, or else those the
/// user selects (Enter with nothing picked asks again; Esc cancels).
pub(crate) fn pick_or_select(ed: &mut Editor, message: &str) -> Result<Picked, Cancelled> {
    let picked = picked_with(ed, ed.pickset().to_vec())?;
    if picked.count() > 0 {
        return Ok(picked);
    }
    loop {
        let ids = ed.ask_selection(Options::<()>::new(message).allow_empty())?;
        let picked = picked_with(ed, ids)?;
        if picked.count() > 0 {
            return Ok(picked);
        }
        ed.say(key!("Select objects first."));
    }
}

/// The picked frames' outlines moved by (`dx`, `dy`), to preview a move.
pub(crate) fn outlines(frames: &Option<Frames>, dx: f64, dy: f64) -> Vec<Entity> {
    let Some(frames) = frames else {
        return Vec::new();
    };
    let shapes = frames.outlines.iter().map(|o| o.entity.translated(dx, dy));
    let windows = (frames.viewports.iter())
        .filter(|v| !frames.clips(v))
        .map(|v| outline(&v.moved_by(dx, dy)));
    shapes.chain(windows).collect()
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
    /// The frames of the clipped viewports whose outline is among `ids`, on
    /// the sheet being edited (a grip edit that moves the outline).
    fn of_outlines(doc: &Document, ids: &[EntityId]) -> Option<Self> {
        frames_of(doc, doc.active_layout()?, &[], ids)
    }

    /// Whether `id` is the outline of one of the viewports.
    pub fn holds(&self, id: EntityId) -> bool {
        self.outlines.iter().any(|o| o.id == id)
    }

    /// Whether `vp` takes the shape of one of the outlines.
    fn clips(&self, vp: &Viewport) -> bool {
        vp.clip.is_some_and(|c| self.holds(c))
    }

    /// Record the picked viewports moved by (`dx`, `dy`), views and outlines
    /// and all.
    pub fn record_move(&self, tx: &mut Transaction<'_>, name: &str, dx: f64, dy: f64) {
        for o in &self.outlines {
            tx.modify(o.id, |e| e.translated(dx, dy));
        }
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
    /// of the others; a clipped one is clipped by a copy of its outline.
    pub fn record_copy(&self, tx: &mut Transaction<'_>, name: &str, dx: f64, dy: f64) {
        let mut originals = self.viewports.clone();
        for vp in &mut originals {
            let source = self.outlines.iter().find(|o| Some(o.id) == vp.clip);
            vp.clip = source.and_then(|o| {
                let copy = (o.entity.translated(dx, dy), o.attrs.clone());
                let add = AddCopies::new(name, vec![copy]).with_sources(vec![o.id]);
                tx.perform(add.in_layout(Some(self.layout)));
                tx.document().objects().last().map(|added| added.id)
            });
        }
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

/// A grip edit that moves (`shift`) or copies objects: record the clipped
/// viewports whose outline is among `ids` moved or copied with it, and
/// return those outlines, which the grip edit then leaves alone.
pub(crate) fn record_shift(
    tx: &mut Transaction<'_>,
    name: &str,
    ids: &[EntityId],
    shift: Option<(f64, f64)>,
    copy: bool,
) -> Vec<EntityId> {
    let Some((dx, dy)) = shift else {
        return Vec::new();
    };
    let Some(frames) = Frames::of_outlines(tx.document(), ids) else {
        return Vec::new();
    };
    if copy {
        frames.record_copy(tx, name, dx, dy);
    } else {
        frames.record_move(tx, name, dx, dy);
    }
    frames.outlines.iter().map(|o| o.id).collect()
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
    picked_with(ed, ed.pickset().to_vec())
}
