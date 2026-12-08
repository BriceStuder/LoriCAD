//! A clipped layout viewport goes with its outline. When an edit erases the
//! object that clips a viewport (ERASE, Delete, cutting it to the clipboard),
//! the viewport is erased too, as in AutoCAD. When an edit reshapes the
//! object (its grips, MIRROR, a STRETCH that catches part of it, PEDIT...),
//! the viewport's rectangle becomes the object's new box and the drawing
//! stays where it is on the sheet, as when a rectangular viewport's corner
//! is dragged. Moving or copying a clipped viewport with its outline is the
//! app's (`viewport_frames.rs`): the view goes with it there. Like the
//! associations (`associations.rs`), what this does joins the edit's undo
//! step. Erasing the viewport itself takes its outline along in the app
//! (`Frames::record_erase` in the app).

use loricad_core::{Bounds, Document, Layout, Viewport};

use crate::{Changes, SetLayouts};

/// How far a box may move, in sheet units, and still count as the same.
const SAME: f64 = 1e-6;

/// The edit that erases the viewports whose outline `changes` removed and
/// reframes those whose outline it changed, or `None` when there are none.
pub(crate) fn follow(doc: &Document, changes: &Changes) -> Option<SetLayouts> {
    if changes.removed.is_empty() && changes.changed.is_empty() {
        return None;
    }
    let orphan = |vp: &Viewport| {
        vp.clip
            .is_some_and(|id| changes.removed.contains(&id) && doc.get(id).is_none())
    };
    let mut erased = false;
    let mut reshaped = false;
    let mut layouts = doc.layouts().to_vec();
    for layout in &mut layouts {
        let before = layout.viewports.len();
        layout.viewports.retain(|vp| !orphan(vp));
        erased |= layout.viewports.len() != before;
        reshaped |= reframe(doc, layout, changes);
    }
    let name = match (erased, reshaped) {
        (true, _) => "Erase viewport",
        (false, true) => "Reshape viewport",
        (false, false) => return None,
    };
    Some(SetLayouts::new(name, layouts))
}

/// Give each viewport of `layout` whose outline `changes` changed the box of
/// its outline, the drawing staying on the sheet. Whether any changed.
fn reframe(doc: &Document, layout: &mut Layout, changes: &Changes) -> bool {
    let mut any = false;
    for vp in &mut layout.viewports {
        let Some(id) = vp.clip.filter(|id| changes.changed.contains(id)) else {
            continue;
        };
        // An outline that cannot clip (opened, crossing itself) leaves the
        // viewport as it was: its last good shape.
        let Ok(frame) = doc.viewport_clip_frame(layout.id, id, Some(vp.id)) else {
            continue;
        };
        if !same(frame, vp.paper_bounds()) {
            *vp = vp.reframed(frame);
            any = true;
        }
    }
    any
}

fn same(a: Bounds, b: Bounds) -> bool {
    [
        a.min.x - b.min.x,
        a.min.y - b.min.y,
        a.max.x - b.max.x,
        a.max.y - b.max.y,
    ]
    .iter()
    .all(|d| d.abs() <= SAME)
}

#[cfg(test)]
mod tests {
    use loricad_core::{Entity, Point, Viewport, ViewportId};

    use crate::{RemoveEntities, Session, SetLayouts};

    fn circle() -> Entity {
        Entity::Circle {
            center: Point::new(100.0, 100.0),
            radius: 40.0,
        }
    }

    /// A session with one layout holding two viewports, the first clipped by
    /// a circle; returns the circle's id.
    fn clipped() -> (Session, loricad_core::EntityId) {
        let mut session = Session::default();
        let mut layout = session.document().new_layout("Layout1", 297.0, 210.0);
        session.perform(SetLayouts::new("Layout", vec![layout.clone()]));
        // The outline lies on the sheet, as VPCLIP requires.
        let attrs = session.document().new_object_attributes();
        let on_sheet = crate::AddCopies::new("Add", vec![(circle(), attrs)]);
        session.perform(on_sheet.in_layout(Some(layout.id)));
        let circle = session.document().objects()[0].id;
        layout.viewports[0].clip = Some(circle);
        let second = ViewportId(layout.viewports[0].id.0 + 1);
        let at = Point::new(250.0, 100.0);
        (layout.viewports).push(Viewport::framing(second, at, 50.0, 50.0, None));
        session.perform(SetLayouts::new("Layout", vec![layout]));
        (session, circle)
    }

    fn viewports(session: &Session) -> Vec<u64> {
        let layouts = session.document().layouts();
        layouts[0].viewports.iter().map(|v| v.id.0).collect()
    }

    #[test]
    fn erasing_the_outline_erases_its_viewport_in_the_same_undo_step() {
        let (mut session, circle) = clipped();
        session.perform(RemoveEntities::new(vec![circle]));
        let before = viewports(&clipped().0);
        assert_eq!(viewports(&session), before[1..]);
        session.undo();
        assert_eq!(viewports(&session), before);
        assert!(session.document().get(circle).is_some());
        session.redo();
        assert_eq!(viewports(&session), before[1..]);
    }

    #[test]
    fn a_transaction_that_erases_the_outline_erases_the_viewport() {
        let (mut session, circle) = clipped();
        session
            .transaction("Erase", |tx| {
                tx.remove(vec![circle]);
                Ok::<(), ()>(())
            })
            .unwrap();
        assert_eq!(viewports(&session).len(), 1);
        session.undo();
        assert_eq!(viewports(&session).len(), 2);
    }

    #[test]
    fn other_erasures_leave_viewports_alone() {
        let (mut session, _) = clipped();
        session.perform(crate::AddEntity::new(circle()));
        let other = session.document().objects()[1].id;
        session.perform(RemoveEntities::new(vec![other]));
        assert_eq!(viewports(&session).len(), 2);
    }
    #[test]
    fn reshaping_the_outline_reframes_its_viewport_and_keeps_the_drawing() {
        let (mut session, circle) = clipped();
        let vp = session.document().layouts()[0].viewports[0].clone();
        let mark = Point::new(130.0, 100.0);
        let model = vp.paper_to_model(mark);
        let bigger = Entity::Circle {
            center: Point::new(100.0, 100.0),
            radius: 60.0,
        };
        session.perform(crate::ModifyEntities::new("Modify", vec![(circle, bigger)]));
        let after = session.document().layouts()[0].viewports[0].clone();
        let b = after.paper_bounds();
        assert!((b.min.x - 40.0).abs() < 1e-9 && (b.max.y - 160.0).abs() < 1e-9);
        let still = after.paper_to_model(mark);
        assert!((still.x - model.x).abs() < 1e-9 && (still.y - model.y).abs() < 1e-9);
        session.undo();
        assert_eq!(session.document().layouts()[0].viewports[0], vp);
    }

    #[test]
    fn an_outline_that_can_no_longer_clip_leaves_the_viewport_as_it_was() {
        let (mut session, circle) = clipped();
        let vp = session.document().layouts()[0].viewports[0].clone();
        let open = Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 0.0),
        };
        session.perform(crate::ModifyEntities::new("Modify", vec![(circle, open)]));
        assert_eq!(session.document().layouts()[0].viewports[0], vp);
    }
}
