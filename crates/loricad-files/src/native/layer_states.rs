//! Layer states saved by name (LAYERSTATE).

use loricad_core::document::layer_states::{LayerState, SavedLayer};
use loricad_core::linetype::LinetypeId;
use loricad_core::{LayerId, Lineweight};
use serde::{Deserialize, Serialize};

use super::ColorDto;

#[derive(Serialize, Deserialize)]
pub(super) struct SavedLayerDto {
    id: u64,
    name: String,
    color: ColorDto,
    linetype: u64,
    lineweight: u16,
    on: bool,
    frozen: bool,
    locked: bool,
    plot: bool,
}

#[derive(Serialize, Deserialize)]
pub(super) struct LayerStateDto {
    name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    description: String,
    layers: Vec<SavedLayerDto>,
}

impl From<&LayerState> for LayerStateDto {
    fn from(state: &LayerState) -> Self {
        Self {
            name: state.name.clone(),
            description: state.description.clone(),
            layers: state
                .layers
                .iter()
                .map(|l| SavedLayerDto {
                    id: l.id.0,
                    name: l.name.clone(),
                    color: l.color.into(),
                    linetype: l.linetype.0,
                    lineweight: l.lineweight.0,
                    on: l.on,
                    frozen: l.frozen,
                    locked: l.locked,
                    plot: l.plot,
                })
                .collect(),
        }
    }
}

impl From<LayerStateDto> for LayerState {
    fn from(dto: LayerStateDto) -> Self {
        Self {
            name: dto.name,
            description: dto.description,
            layers: dto
                .layers
                .into_iter()
                .map(|l| SavedLayer {
                    id: LayerId(l.id),
                    name: l.name,
                    on: l.on,
                    frozen: l.frozen,
                    locked: l.locked,
                    plot: l.plot,
                    color: l.color.into(),
                    linetype: LinetypeId(l.linetype),
                    lineweight: Lineweight(l.lineweight),
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Color, Document, Layer};

    use super::*;
    use crate::native::tests::roundtrip;

    #[test]
    fn saved_layer_states_round_trip() {
        let mut doc = Document::default();
        let mut walls = Layer::new(LayerId(3), "Walls");
        walls.color = Color::Rgb(9, 8, 7);
        walls.on = false;
        walls.locked = true;
        walls.plot = false;
        doc.push_layer(walls);
        let state = LayerState::capture("Plan", "ground floor", doc.layers());
        doc.set_layer_states(vec![state.clone()]);
        let back = roundtrip(&doc);
        assert_eq!(back.layer_states(), [state]);
    }

    #[test]
    fn a_drawing_without_states_has_none() {
        assert!(roundtrip(&Document::default()).layer_states().is_empty());
    }
}
