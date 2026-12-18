//! Reordering the layout tabs by dragging one along the bar.
//!
//! A drop lands in a *gap*: gap 0 is before the first layout, gap `n` after
//! the last one. The Model tab always stays first.

use loricad_commands::SetLayouts;
use loricad_core::{Layout, LayoutId};

use crate::state::AppState;

/// The layouts with `id` moved into `gap`, or `None` when that leaves the
/// order as it was (the gap either side of the layout itself) or the layout
/// is not there.
pub fn moved(layouts: &[Layout], id: LayoutId, gap: usize) -> Option<Vec<Layout>> {
    let from = layouts.iter().position(|l| l.id == id)?;
    let gap = gap.min(layouts.len());
    if gap == from || gap == from + 1 {
        return None;
    }
    let mut order = layouts.to_vec();
    let layout = order.remove(from);
    order.insert(if gap > from { gap - 1 } else { gap }, layout);
    Some(order)
}

impl AppState {
    /// Move a layout's tab into `gap`, as one undo step. The space being
    /// edited does not change.
    pub fn move_layout(&mut self, id: LayoutId, gap: usize) {
        let Some(order) = moved(self.session().document().layouts(), id, gap) else {
            return;
        };
        self.interrupt_command();
        let session = &mut self.docs[self.active].session;
        let _ = session.transaction("Move layout", |tx| {
            tx.perform(SetLayouts::new("Move layout", order));
            Ok::<(), ()>(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_canvas::Space;

    /// A drawing with three layouts, A, B and C, and the Model tab active.
    fn three() -> (AppState, [LayoutId; 3]) {
        let mut state = AppState::new();
        let mut ids = [LayoutId(0); 3];
        for id in &mut ids {
            state.new_layout();
            let Space::Paper(new) = state.space() else {
                panic!("a new layout is entered");
            };
            *id = new;
        }
        state.enter_model();
        (state, ids)
    }

    fn order(state: &AppState) -> Vec<LayoutId> {
        let document = state.session().document();
        document.layouts().iter().map(|l| l.id).collect()
    }

    #[test]
    fn a_layout_moves_into_the_gap_it_is_dropped_in() {
        let (mut state, [a, b, c]) = three();
        state.move_layout(a, 3);
        assert_eq!(order(&state), [b, c, a]);
        state.move_layout(c, 0);
        assert_eq!(order(&state), [c, b, a]);
        state.move_layout(a, 1);
        assert_eq!(order(&state), [c, a, b]);
        assert_eq!(state.space(), Space::Model, "moving does not switch tabs");
        assert_eq!(state.session().document().validate(), Ok(()));
    }

    #[test]
    fn dropping_a_layout_beside_itself_changes_nothing() {
        let (mut state, [a, b, c]) = three();
        let before = state.session().history().position();
        state.move_layout(b, 1);
        state.move_layout(b, 2);
        assert_eq!(order(&state), [a, b, c]);
        assert_eq!(state.session().history().position(), before, "no undo step");
    }

    #[test]
    fn a_move_is_one_undo_step() {
        let (mut state, [a, b, c]) = three();
        state.move_layout(c, 0);
        state.undo();
        assert_eq!(order(&state), [a, b, c]);
        state.redo();
        assert_eq!(order(&state), [c, a, b]);
    }

    #[test]
    fn a_copy_lands_in_the_gap_it_is_dropped_in() {
        let (mut state, [a, b, c]) = three();
        state.duplicate_layout(c, Some(1));
        let Space::Paper(copy) = state.space() else {
            panic!("the copy is entered");
        };
        assert_eq!(order(&state), [a, copy, b, c]);
        state.undo();
        assert_eq!(order(&state), [a, b, c]);
    }
}
