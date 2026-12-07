//! LAYISO and LAYUNISO: turn off (or lock) every layer but those of the
//! objects chosen, and put them back. Objects selected beforehand are used
//! without asking. The layers left alone are the chosen ones, the current
//! layer and frozen ones. LAYUNISO puts back every layer isolation changed,
//! as it was before the first LAYISO since the last LAYUNISO. AutoCAD's "lock
//! and fade" is "Lock" here: locked layers are not drawn faded.

use loricad_commands::{Answer, Cancelled, Editor, ModifyLayers, Options, Wording};
use loricad_core::layer_isolate::{self, IsolateMode};
use loricad_core::{EntityId, Layer, LayerId};
use loricad_ui::key;

/// The layers `ids` are on, each once.
fn layers_of(ed: &Editor, ids: Vec<EntityId>) -> Result<Vec<LayerId>, Cancelled> {
    ed.read(move |doc| {
        let mut on: Vec<LayerId> = ids
            .iter()
            .filter_map(|id| doc.object(*id))
            .map(|o| o.attrs.layer)
            .collect();
        on.sort_unstable();
        on.dedup();
        on
    })
}

/// The objects to isolate: selected beforehand, or chosen now, with the
/// Settings option offered.
fn choose(ed: &mut Editor) -> Result<Vec<EntityId>, Cancelled> {
    if !ed.pickset().is_empty() {
        return Ok(ed.pickset().to_vec());
    }
    loop {
        let options = Options::<()>::new(key!("Select objects on the layers to be isolated"))
            .keyword("Settings", "S");
        match ed.ask_selection_or_keyword(options, "")? {
            Answer::Value(ids) => return Ok(ids),
            Answer::Keyword(_) => {
                let mut isolation = ed.layer_isolation()?;
                let options = Options::<String>::new(key!("Enter setting for other layers"))
                    .keyword("Off", "O")
                    .keyword("Lock", "L")
                    .default(match isolation.mode {
                        IsolateMode::Off => "Off".to_owned(),
                        IsolateMode::Lock => "Lock".to_owned(),
                    });
                isolation.mode = if ed.get_keyword(options)? == "Lock" {
                    IsolateMode::Lock
                } else {
                    IsolateMode::Off
                };
                ed.set_layer_isolation(isolation)?;
            }
            Answer::Enter => return Err(Cancelled),
        }
    }
}

/// LAYISO.
pub fn isolate_layers(ed: &mut Editor) -> Result<(), Cancelled> {
    let chosen = choose(ed)?;
    let keep = layers_of(ed, chosen.clone())?;
    let mut isolation = ed.layer_isolation()?;
    let mode = isolation.mode;
    let (all, current) = ed.read(|doc| (doc.layers().to_vec(), doc.current_layer()))?;
    let changed = layer_isolate::isolate(&all, &keep, current, mode);
    ed.deselect(chosen);
    if changed.is_empty() {
        ed.say(key!("No other layers to isolate from."));
        return Ok(());
    }
    isolation.saved = layer_isolate::remember(&isolation.saved, &all, &changed);
    let count = changed.len();
    perform(ed, "Isolate layers", changed)?;
    ed.set_layer_isolation(isolation)?;
    let (one, many) = match mode {
        IsolateMode::Off => (
            key!("%{count} layer has been turned off."),
            key!("%{count} layers have been turned off."),
        ),
        IsolateMode::Lock => (
            key!("%{count} layer has been locked."),
            key!("%{count} layers have been locked."),
        ),
    };
    ed.say(Wording::count(count, one, many));
    Ok(())
}

/// LAYUNISO.
pub fn unisolate_layers(ed: &mut Editor) -> Result<(), Cancelled> {
    let mut isolation = ed.layer_isolation()?;
    let saved = std::mem::take(&mut isolation.saved);
    let all: Vec<Layer> = ed.read(|doc| doc.layers().to_vec())?;
    let changed = layer_isolate::restore(&all, &saved);
    ed.set_layer_isolation(isolation)?;
    if changed.is_empty() {
        ed.say(key!("No layers are isolated."));
        return Ok(());
    }
    let count = changed.len();
    perform(ed, "Unisolate layers", changed)?;
    ed.say(Wording::count(
        count,
        key!("%{count} layer has been restored."),
        key!("%{count} layers have been restored."),
    ));
    Ok(())
}

fn perform(ed: &Editor, name: &'static str, layers: Vec<Layer>) -> Result<(), Cancelled> {
    ed.transaction(name, move |tx| {
        tx.perform(ModifyLayers::new(name, layers));
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use loricad_commands::{ModifyAttributes, Reply};
    use loricad_core::{Attributes, Entity, Point};

    use super::*;
    use crate::state::AppState;

    fn line(y: f64) -> Entity {
        Entity::Line {
            start: Point::new(0.0, y),
            end: Point::new(10.0, y),
        }
    }

    /// A line on layer 0 (current), one on "Layer1" and one on "Layer2".
    fn drawing() -> (AppState, [EntityId; 3], [LayerId; 2]) {
        let mut state = AppState::new();
        for y in [0.0, 5.0, 10.0] {
            state.add_entity(line(y));
        }
        let (one, two) = (state.new_layer(), state.new_layer());
        let objects = state.session().document().objects().to_vec();
        let ids = [objects[0].id, objects[1].id, objects[2].id];
        state.perform(ModifyAttributes::new(
            "Spread",
            vec![
                (ids[1], Attributes::on_layer(one)),
                (ids[2], Attributes::on_layer(two)),
            ],
        ));
        (state, ids, [one, two])
    }

    fn layer(state: &AppState, id: LayerId) -> Layer {
        state.session().document().layer(id).cloned().unwrap()
    }

    #[test]
    fn selected_objects_keep_their_layers_and_unisolate_puts_the_rest_back() {
        let (mut state, ids, [one, two]) = drawing();
        state.select_ids([ids[1]], false);
        state.start_command("LAYISO", isolate_layers);
        state.settle_command();
        assert!(!state.command_running(), "no question when selected first");
        assert!(layer(&state, one).on);
        assert!(!layer(&state, two).on);
        assert!(
            layer(&state, LayerId::DEFAULT).on,
            "the current layer stays"
        );
        assert!(state.selection().is_empty());

        state.start_command("LAYUNISO", unisolate_layers);
        state.settle_command();
        assert!(layer(&state, two).on);
        let last = state.cmdline.log.last().cloned().unwrap_or_default();
        assert_eq!(last, "1 layer has been restored.");
        state.start_command("LAYUNISO", unisolate_layers);
        state.settle_command();
        let last = state.cmdline.log.last().cloned().unwrap_or_default();
        assert_eq!(last, "No layers are isolated.");
    }

    #[test]
    fn picking_asks_and_the_settings_option_makes_it_lock() {
        let (mut state, ids, [one, two]) = drawing();
        state.start_command("LAYISO", isolate_layers);
        state.settle_command();
        state.answer_keyword("Settings");
        state.settle_command();
        state.answer_keyword("Lock");
        state.settle_command();
        state.reply(Reply::Selection(vec![ids[2]]));
        state.settle_command();
        assert!(!state.command_running());
        assert!(layer(&state, one).locked && layer(&state, one).on);
        assert!(!layer(&state, two).locked);

        // One undo step takes the isolation back.
        state.undo();
        assert!(!layer(&state, one).locked);
    }
}
