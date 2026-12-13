//! Edits that complete a drawing as it was opened, such as the external
//! references read when it opens: like what the file brought, they are not
//! an undo step and do not mark the drawing modified.

use std::sync::Arc;

use crate::{Action, Session, Transaction};

impl Session {
    /// Make edits that belong to the drawing as it was opened: no undo step,
    /// and the drawing is as modified as it was. Only while there is nothing
    /// to undo or redo: once the user has edited, the edits are an ordinary
    /// undo step named `name`, so undoing an earlier step never meets a
    /// drawing it does not know. As with [`transaction`](Self::transaction),
    /// an error reverts every edit.
    pub fn transaction_as_opened<T, E>(
        &mut self,
        name: &str,
        edit: impl FnOnce(&mut Transaction) -> Result<T, E>,
    ) -> Result<T, E> {
        if self.history.can_undo() || self.history.can_redo() {
            return self.transaction(name, edit);
        }
        let mut tx = Transaction::new(Arc::make_mut(&mut self.document));
        match tx.run(edit) {
            Ok(value) => {
                if let Some(batch) = tx.finish(name) {
                    self.revision += 1;
                    self.dirty.merge(batch.changes().dirty());
                }
                self.debug_check();
                Ok(value)
            }
            Err(error) => {
                tx.rollback();
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Entity, Point};

    use super::*;

    fn line() -> Entity {
        Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 0.0),
        }
    }

    #[test]
    fn an_edit_to_a_drawing_just_opened_leaves_no_step_and_no_change_mark() {
        let mut session = Session::with_document(Default::default());
        let before = session.revision();
        session
            .transaction_as_opened("Load", |tx| {
                tx.add(line());
                Ok::<_, ()>(())
            })
            .unwrap();
        assert_eq!(session.document().len(), 1);
        assert!(!session.history().can_undo());
        assert!(!session.is_modified());
        assert!(session.revision() > before, "what is drawn is drawn again");
    }

    #[test]
    fn after_the_users_own_edit_it_is_an_undo_step() {
        let mut session = Session::with_document(Default::default());
        session
            .transaction("Line", |tx| {
                tx.add(line());
                Ok::<_, ()>(())
            })
            .unwrap();
        session
            .transaction_as_opened("Load", |tx| {
                tx.add(line());
                Ok::<_, ()>(())
            })
            .unwrap();
        assert_eq!(session.history().undo_name().as_deref(), Some("Load"));
    }

    #[test]
    fn an_error_changes_nothing() {
        let mut session = Session::with_document(Default::default());
        let result = session.transaction_as_opened("Load", |tx| {
            tx.add(line());
            Err::<(), _>("no")
        });
        assert_eq!(result, Err("no"));
        assert_eq!(session.document().len(), 0);
    }
}
