//! What the Layer States Manager does to the drawing's saved layer states:
//! each is one undo step and says what happened in the command line.

use loricad_commands::{ModifyLayers, SetLayerStates};
use loricad_core::document::layer_states::{state_key, LayerState, NameProblem};
use rust_i18n::t;

use crate::state::AppState;

/// Why a layer state could not be named so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateError {
    Empty,
    /// A state of that name exists already.
    Taken(String),
}

impl StateError {
    /// What to tell the user.
    pub fn text(&self) -> String {
        match self {
            StateError::Empty => t!("A layer state needs a name.").into_owned(),
            StateError::Taken(name) => t!(
                "A layer state named \"%{name}\" already exists.",
                name = name
            )
            .into_owned(),
        }
    }
}

impl AppState {
    fn layer_states_now(&self) -> Vec<LayerState> {
        self.session().document().layer_states().to_vec()
    }

    fn say_done(&mut self, text: String) {
        self.message = text.clone();
        self.cmdline.say(text);
    }

    /// Save the layers as they are under a new name.
    pub fn layer_state_new(&mut self, name: &str, description: &str) -> Result<(), StateError> {
        let name = name.trim();
        match self.session().document().check_state_name(name) {
            Err(NameProblem::Empty) => return Err(StateError::Empty),
            Err(NameProblem::Taken) => return Err(StateError::Taken(name.to_owned())),
            Ok(()) => {}
        }
        let layers = self.session().document().layers().to_vec();
        let mut all = self.layer_states_now();
        all.push(LayerState::capture(name, description, &layers));
        self.perform(SetLayerStates::new("Save layer state", all));
        self.say_done(t!("Layer state \"%{name}\" has been saved.", name = name).into_owned());
        Ok(())
    }

    /// Save the layers as they are over the state `name`, keeping its
    /// description.
    pub fn layer_state_update(&mut self, name: &str) {
        let layers = self.session().document().layers().to_vec();
        let mut all = self.layer_states_now();
        let Some(state) = all.iter_mut().find(|s| s.name == name) else {
            return;
        };
        *state = LayerState::capture(&state.name, &state.description, &layers);
        self.perform(SetLayerStates::new("Update layer state", all));
        self.say_done(t!("Layer state \"%{name}\" has been updated.", name = name).into_owned());
    }

    /// Put the layers back as the state `name` has them.
    pub fn layer_state_restore(&mut self, name: &str) {
        let Some(state) = self.session().document().layer_state(name).cloned() else {
            return;
        };
        let changed = state.restore(self.session().document().layers());
        if changed.is_empty() {
            self.say_done(
                t!(
                    "Layers already match layer state \"%{name}\".",
                    name = &state.name
                )
                .into_owned(),
            );
            return;
        }
        self.perform(ModifyLayers::new("Restore layer state", changed));
        self.say_done(
            t!(
                "Layer state \"%{name}\" has been restored.",
                name = &state.name
            )
            .into_owned(),
        );
    }

    /// Give the state `old` a new name and description.
    pub fn layer_state_edit(
        &mut self,
        old: &str,
        name: &str,
        description: &str,
    ) -> Result<(), StateError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(StateError::Empty);
        }
        let taken = self.session().document().layer_state(name).is_some();
        if taken && state_key(name) != state_key(old) {
            return Err(StateError::Taken(name.to_owned()));
        }
        let mut all = self.layer_states_now();
        let Some(state) = all.iter_mut().find(|s| s.name == old) else {
            return Ok(());
        };
        if state.name == name && state.description == description {
            return Ok(());
        }
        state.name = name.to_owned();
        state.description = description.to_owned();
        self.perform(SetLayerStates::new("Edit layer state", all));
        Ok(())
    }

    pub fn layer_state_delete(&mut self, name: &str) {
        let all: Vec<LayerState> = self
            .layer_states_now()
            .into_iter()
            .filter(|s| s.name != name)
            .collect();
        self.perform(SetLayerStates::new("Delete layer state", all));
        self.say_done(t!("Layer state \"%{name}\" has been deleted.", name = name).into_owned());
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::LayerId;

    use super::*;

    fn walls(state: &AppState) -> loricad_core::Layer {
        let doc = state.session().document();
        doc.layers()
            .iter()
            .find(|l| l.id != LayerId::DEFAULT)
            .cloned()
            .unwrap()
    }

    #[test]
    fn new_update_restore_edit_and_delete_are_each_one_undo_step() {
        let mut state = AppState::new();
        state.new_layer();
        assert!(state.layer_state_new("Plan", "ground floor").is_ok());
        assert!(
            state.layer_state_new("PLAN", "").is_err(),
            "taken in any case"
        );
        assert!(state.layer_state_new(" ", "").is_err());

        state.perform(ModifyLayers::new(
            "Off",
            vec![loricad_core::Layer {
                on: false,
                ..walls(&state)
            }],
        ));
        state.layer_state_restore("Plan");
        assert!(walls(&state).on);

        state.perform(ModifyLayers::new(
            "Off",
            vec![loricad_core::Layer {
                on: false,
                ..walls(&state)
            }],
        ));
        state.layer_state_update("Plan");
        let saved = state
            .session()
            .document()
            .layer_state("Plan")
            .cloned()
            .unwrap();
        assert_eq!(
            saved.description, "ground floor",
            "update keeps the description"
        );
        assert!(!saved
            .layers
            .iter()
            .any(|l| l.id == walls(&state).id && l.on));

        assert!(state.layer_state_edit("Plan", "Roof", "top").is_ok());
        let doc = state.session().document();
        assert!(doc.layer_state("Plan").is_none());
        assert_eq!(doc.layer_state("Roof").unwrap().description, "top");

        state.layer_state_delete("Roof");
        assert!(state.session().document().layer_states().is_empty());
        state.undo();
        assert_eq!(state.session().document().layer_states().len(), 1);
    }

    #[test]
    fn a_rename_may_change_only_the_case_but_not_take_another_name() {
        let mut state = AppState::new();
        assert!(state.layer_state_new("Plan", "").is_ok());
        assert!(state.layer_state_new("Section", "").is_ok());
        assert!(state.layer_state_edit("Plan", "PLAN", "").is_ok());
        assert_eq!(state.session().document().layer_states()[0].name, "PLAN");
        assert!(state.layer_state_edit("PLAN", "section", "").is_err());
    }
}
