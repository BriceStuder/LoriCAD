//! The buttons of the Array tab that run an option of ARRAYEDIT on the
//! selected array: Edit Source, Replace Item and Reset Array. Each starts
//! ARRAYEDIT on the array and answers its first prompt with the option.

use crate::array_edit::edit_array;
use crate::state::AppState;

/// What a button asks ARRAYEDIT to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ArrayTabAction {
    EditSource,
    ReplaceItem,
    Reset,
}

impl ArrayTabAction {
    /// The ARRAYEDIT option that does it.
    fn option(self) -> &'static str {
        match self {
            ArrayTabAction::EditSource => "SOUrce",
            ArrayTabAction::ReplaceItem => "REPlace item",
            ArrayTabAction::Reset => "RESet",
        }
    }
}

impl AppState {
    /// Run `action` on the selected array.
    pub fn array_tab_action(&mut self, action: ArrayTabAction) {
        if !self.array_tab_ready() {
            return;
        }
        let Some(&id) = self.selected_array().and_then(|a| a.sources.first()) else {
            return;
        };
        self.defaults()
            .array_first
            .change(|f| f.option = Some(action.option()));
        self.start_command("ARRAYEDIT", move |ed| edit_array(ed, id));
    }
}

#[cfg(test)]
mod tests {
    use loricad_commands::{RemoveEntities, Reply};
    use loricad_core::{Entity, Point};

    use super::*;
    use crate::array_cmd::array_rect;

    /// A square arrayed 3 across and 2 up, and the array picked whole.
    fn grid() -> AppState {
        let mut state = AppState::new();
        state.add_entity(Entity::Rectangle {
            min: Point::new(0.0, 0.0),
            max: Point::new(2.0, 2.0),
        });
        state.select_all();
        state.start_command("ARRAYRECT", array_rect);
        state.settle_command();
        for r in [
            Reply::Keyword("COUnt".into()),
            Reply::Number(3.0),
            Reply::Number(2.0),
            Reply::Enter,
        ] {
            state.reply(r);
            state.settle_command();
        }
        pick(&mut state);
        state
    }

    fn pick(state: &mut AppState) {
        let doc = state.session().document();
        let members = {
            let a = &doc.arrays()[0];
            a.sources
                .iter()
                .chain(&a.items)
                .copied()
                .collect::<Vec<_>>()
        };
        state.click_select(None, false);
        state.select_ids(members, false);
    }

    #[test]
    fn the_edit_source_button_hides_the_copies_and_picks_the_source() {
        let mut state = grid();
        state.array_tab_action(ArrayTabAction::EditSource);
        state.settle_command();
        assert!(!state.command_running());
        let doc = state.session().document();
        assert_eq!(doc.hidden_objects().len(), 5);
        assert_eq!(state.selection().len(), 1);
    }

    #[test]
    fn the_reset_button_brings_erased_items_back_and_finishes() {
        let mut state = grid();
        let item = state.session().document().arrays()[0].items[1];
        state.perform(RemoveEntities::new(vec![item]));
        assert_eq!(state.session().document().arrays()[0].overrides.len(), 1);
        pick(&mut state);
        state.array_tab_action(ArrayTabAction::Reset);
        state.settle_command();
        assert!(!state.command_running(), "no prompt is left to answer");
        let record = &state.session().document().arrays()[0];
        assert!(record.overrides.is_empty());
        assert_eq!(record.items.len(), 5);
    }

    #[test]
    fn the_replace_button_asks_for_the_objects() {
        let mut state = grid();
        state.array_tab_action(ArrayTabAction::ReplaceItem);
        state.settle_command();
        let ask = state.waiting().unwrap();
        assert_eq!(ask.message, "Select replacement objects");
    }
}
