//! A clipped layout viewport goes with its outline: when an edit erases the
//! object that clips a viewport (ERASE, Delete, cutting it to the clipboard),
//! the viewport is erased too, as in AutoCAD. Like the associations
//! (`associations.rs`), the viewport's removal joins the edit's undo step.
//! Erasing the viewport itself takes its outline along in the app
//! (`Frames::record_erase` in the app).

use loricad_core::{Document, Viewport};

use crate::{Changes, SetLayouts};

/// The edit that erases the viewports whose outline `changes` removed, or
/// `None` when there are none.
pub(crate) fn follow(doc: &Document, changes: &Changes) -> Option<SetLayouts> {
    if changes.removed.is_empty() {
        return None;
    }
    let orphan = |vp: &Viewport| {
        vp.clip
            .is_some_and(|id| changes.removed.contains(&id) && doc.get(id).is_none())
    };
    if !doc.layouts().iter().any(|l| l.viewports.iter().any(orphan)) {
        return None;
    }
    let mut layouts = doc.layouts().to_vec();
    for layout in &mut layouts {
        layout.viewports.retain(|vp| !orphan(vp));
    }
    Some(SetLayouts::new("Erase viewport", layouts))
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
        session.perform(crate::AddEntity::new(circle()));
        let circle = session.document().objects()[0].id;
        let mut layout = session.document().new_layout("Layout1", 297.0, 210.0);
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
}
