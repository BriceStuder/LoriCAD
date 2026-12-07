//! Undoable editing of the layer states saved in the drawing.

use loricad_core::document::layer_states::LayerState;
use loricad_core::Document;

use crate::{Action, Changes};

/// Replace the saved layer states. Applying and reverting both swap.
pub struct SetLayerStates {
    name: String,
    states: Vec<LayerState>,
}

impl SetLayerStates {
    pub fn new(name: impl Into<String>, states: Vec<LayerState>) -> Self {
        Self {
            name: name.into(),
            states,
        }
    }
}

impl Action for SetLayerStates {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn apply(&mut self, doc: &mut Document) {
        self.states = doc.set_layer_states(std::mem::take(&mut self.states));
    }

    fn revert(&mut self, doc: &mut Document) {
        self.apply(doc);
    }

    fn changes(&self) -> Changes {
        Changes {
            layers: true,
            ..Changes::default()
        }
    }
}
