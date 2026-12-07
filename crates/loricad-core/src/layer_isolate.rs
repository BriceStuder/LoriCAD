//! Layer isolation (LAYISO, LAYUNISO): turn off or lock every layer but the
//! ones chosen, and put them back. Pure: the commands ask and record.

use crate::{Layer, LayerId};

/// How the other layers are put aside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IsolateMode {
    /// Turn them off (hidden).
    #[default]
    Off,
    /// Lock them (shown, but not selectable).
    Lock,
}

/// What a layer was before isolation changed it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedLayer {
    pub id: LayerId,
    pub on: bool,
    pub locked: bool,
}

/// What LAYUNISO needs, and the mode LAYISO uses. Kept with the session, not
/// the drawing: it is neither saved nor part of the history.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayerIsolation {
    pub mode: IsolateMode,
    /// The layers isolation changed, as they were before the first change.
    pub saved: Vec<SavedLayer>,
}

/// The layers to put aside, changed, for isolating `keep`. The current layer,
/// frozen layers and layers already put aside the same way are left alone.
pub fn isolate(
    layers: &[Layer],
    keep: &[LayerId],
    current: LayerId,
    mode: IsolateMode,
) -> Vec<Layer> {
    layers
        .iter()
        .filter(|l| !keep.contains(&l.id) && l.id != current && !l.frozen)
        .filter_map(|l| match mode {
            IsolateMode::Off if l.on => Some(Layer {
                on: false,
                ..l.clone()
            }),
            IsolateMode::Lock if l.on && !l.locked => Some(Layer {
                locked: true,
                ..l.clone()
            }),
            _ => None,
        })
        .collect()
}

/// The layers of `changed` as they were before `layers` (the drawing now) had
/// them put aside, to merge into what is already saved: a layer already
/// saved keeps its first state.
pub fn remember(saved: &[SavedLayer], layers: &[Layer], changed: &[Layer]) -> Vec<SavedLayer> {
    let mut out = saved.to_vec();
    for c in changed {
        if out.iter().any(|s| s.id == c.id) {
            continue;
        }
        if let Some(l) = layers.iter().find(|l| l.id == c.id) {
            out.push(SavedLayer {
                id: l.id,
                on: l.on,
                locked: l.locked,
            });
        }
    }
    out
}

/// The layers of `layers` that `saved` would change back, changed. A layer
/// deleted since is skipped.
pub fn restore(layers: &[Layer], saved: &[SavedLayer]) -> Vec<Layer> {
    saved
        .iter()
        .filter_map(|s| {
            let l = layers.iter().find(|l| l.id == s.id)?;
            (l.on != s.on || l.locked != s.locked).then(|| Layer {
                on: s.on,
                locked: s.locked,
                ..l.clone()
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layers() -> Vec<Layer> {
        (0..4)
            .map(|i| Layer::new(LayerId(i), format!("L{i}")))
            .collect()
    }

    #[test]
    fn the_others_are_turned_off_but_not_the_kept_or_current_or_frozen() {
        let mut all = layers();
        all[3].frozen = true;
        let out = isolate(&all, &[LayerId(1)], LayerId(0), IsolateMode::Off);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, LayerId(2));
        assert!(!out[0].on);
    }

    #[test]
    fn lock_mode_locks_only_layers_that_are_on_and_unlocked() {
        let mut all = layers();
        all[2].locked = true;
        all[3].on = false;
        let out = isolate(&all, &[LayerId(0)], LayerId(0), IsolateMode::Lock);
        let ids: Vec<_> = out.iter().map(|l| l.id).collect();
        assert_eq!(ids, [LayerId(1)]);
        assert!(out[0].locked && out[0].on);
    }

    #[test]
    fn a_second_isolation_keeps_the_first_state_and_restore_undoes_both() {
        let mut all = layers();
        let first = isolate(&all, &[LayerId(1)], LayerId(0), IsolateMode::Off);
        let saved = remember(&[], &all, &first);
        for c in &first {
            all[c.id.0 as usize] = c.clone();
        }
        let second = isolate(&all, &[LayerId(2)], LayerId(0), IsolateMode::Lock);
        let saved = remember(&saved, &all, &second);
        for c in &second {
            all[c.id.0 as usize] = c.clone();
        }
        assert_eq!(saved.len(), 3, "layers 1, 2 and 3 are each saved once");
        for c in restore(&all, &saved) {
            all[c.id.0 as usize] = c.clone();
        }
        assert_eq!(all, layers());
    }

    #[test]
    fn restore_skips_a_deleted_layer_and_one_already_back() {
        let all = layers();
        let saved = [
            SavedLayer {
                id: LayerId(9),
                on: false,
                locked: false,
            },
            SavedLayer {
                id: LayerId(1),
                on: true,
                locked: false,
            },
        ];
        assert!(restore(&all, &saved).is_empty());
    }
}
