//! Named layer states (LAYERSTATE): the properties of every layer, saved
//! under a name and put back later. They belong to the drawing. Pure: the
//! commands ask and record.

use crate::linetype::LinetypeId;
use crate::{Color, Document, Layer, LayerId, Lineweight};

/// One layer as a state saved it.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedLayer {
    pub id: LayerId,
    /// The layer's name when saved, for telling which layer an entry was if
    /// its id is gone.
    pub name: String,
    pub on: bool,
    pub frozen: bool,
    pub locked: bool,
    pub plot: bool,
    pub color: Color,
    pub linetype: LinetypeId,
    pub lineweight: Lineweight,
}

impl SavedLayer {
    fn of(layer: &Layer) -> Self {
        Self {
            id: layer.id,
            name: layer.name.clone(),
            on: layer.on,
            frozen: layer.frozen,
            locked: layer.locked,
            plot: layer.plot,
            color: layer.color,
            linetype: layer.linetype,
            lineweight: layer.lineweight,
        }
    }

    fn put_on(&self, layer: &Layer) -> Layer {
        Layer {
            on: self.on,
            frozen: self.frozen,
            locked: self.locked,
            plot: self.plot,
            color: self.color,
            linetype: self.linetype,
            lineweight: self.lineweight,
            ..layer.clone()
        }
    }
}

/// A named set of saved layers.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerState {
    pub name: String,
    pub description: String,
    pub layers: Vec<SavedLayer>,
}

/// The key names are compared by: case-insensitive and trimmed, like the
/// other named tables.
pub fn state_key(name: &str) -> String {
    name.trim().to_uppercase()
}

impl LayerState {
    /// The state of `layers` as they are now.
    pub fn capture(name: &str, description: &str, layers: &[Layer]) -> Self {
        Self {
            name: name.trim().to_owned(),
            description: description.to_owned(),
            layers: layers.iter().map(SavedLayer::of).collect(),
        }
    }

    /// The layers of `layers` this state would change, changed. A layer
    /// the state does not know (made since) is left alone, and an entry for
    /// a layer that is gone is skipped.
    pub fn restore(&self, layers: &[Layer]) -> Vec<Layer> {
        self.layers
            .iter()
            .filter_map(|saved| {
                let now = layers.iter().find(|l| l.id == saved.id)?;
                let put = saved.put_on(now);
                (put != *now).then_some(put)
            })
            .collect()
    }
}

/// Why a name cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameProblem {
    Empty,
    /// A state of that name exists already.
    Taken,
}

impl Document {
    /// The saved layer states, in the order they were made.
    pub fn layer_states(&self) -> &[LayerState] {
        &self.layer_states
    }

    /// The state named `name` (any case).
    pub fn layer_state(&self, name: &str) -> Option<&LayerState> {
        let key = state_key(name);
        self.layer_states.iter().find(|s| state_key(&s.name) == key)
    }

    /// Whether `name` could name a new state.
    pub fn check_state_name(&self, name: &str) -> Result<(), NameProblem> {
        if name.trim().is_empty() {
            Err(NameProblem::Empty)
        } else if self.layer_state(name).is_some() {
            Err(NameProblem::Taken)
        } else {
            Ok(())
        }
    }

    /// Replace the saved states, dropping any with an empty name and any
    /// repeating an earlier name. Returns the states that were there.
    pub fn set_layer_states(&mut self, mut states: Vec<LayerState>) -> Vec<LayerState> {
        let mut seen = std::collections::HashSet::new();
        states.retain_mut(|s| {
            s.name = s.name.trim().to_owned();
            !s.name.is_empty() && seen.insert(state_key(&s.name))
        });
        std::mem::replace(&mut self.layer_states, states)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layers() -> Vec<Layer> {
        (0..3)
            .map(|i| Layer::new(LayerId(i), format!("L{i}")))
            .collect()
    }

    #[test]
    fn restore_changes_only_what_differs_and_leaves_new_layers_alone() {
        let mut all = layers();
        let state = LayerState::capture(" Plan ", "", &all);
        assert_eq!(state.name, "Plan");
        all[1].on = false;
        all[1].color = Color::Rgb(1, 2, 3);
        all.push(Layer::new(LayerId(7), "Later"));
        let changed = state.restore(&all);
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].id, LayerId(1));
        assert!(changed[0].on);
        assert_eq!(changed[0].color, Color::Foreground);
        assert_eq!(changed[0].name, "L1", "the name is the drawing's");
    }

    #[test]
    fn an_entry_for_a_deleted_layer_is_skipped() {
        let all = layers();
        let state = LayerState::capture("S", "", &all);
        assert!(state.restore(&all[..2]).is_empty());
    }

    #[test]
    fn names_are_unique_in_any_case_and_never_empty() {
        let mut doc = Document::default();
        let one = LayerState::capture("Plan", "", doc.layers());
        let same = LayerState::capture("PLAN", "", doc.layers());
        let blank = LayerState::capture("  ", "", doc.layers());
        doc.set_layer_states(vec![one, same, blank]);
        assert_eq!(doc.layer_states().len(), 1);
        assert!(doc.layer_state("plan").is_some());
        assert_eq!(doc.check_state_name("pLAN"), Err(NameProblem::Taken));
        assert_eq!(doc.check_state_name(" "), Err(NameProblem::Empty));
        assert_eq!(doc.check_state_name("Section"), Ok(()));
    }
}
