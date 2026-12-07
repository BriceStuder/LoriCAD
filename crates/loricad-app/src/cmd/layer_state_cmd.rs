//! LAYERSTATE: save the properties of every layer under a name, put them
//! back, rename, delete and list them, from the command line (AutoCAD's
//! -LAYERSTATE). The saved states are part of the drawing. The Layer States
//! Manager dialog is not built.

use loricad_commands::{
    Cancelled, Editor, ModifyLayers, Options, SetLayerStates, TextOptions, Wording,
};
use loricad_core::document::layer_states::{LayerState, NameProblem};
use loricad_ui::key;

/// LAYERSTATE.
pub fn layer_state(ed: &mut Editor) -> Result<(), Cancelled> {
    let options = Options::<String>::new(key!("Enter an option"))
        .keyword("Save", "S")
        .keyword("Restore", "R")
        .keyword("reName", "N")
        .keyword("Delete", "D")
        .keyword("List", "L")
        .default("Restore".to_owned());
    match ed.get_keyword(options)?.as_str() {
        "Save" => save(ed),
        "Restore" => restore(ed),
        "reName" => rename(ed),
        "Delete" => delete(ed),
        _ => list(ed),
    }
}

fn states(ed: &Editor) -> Result<Vec<LayerState>, Cancelled> {
    ed.read(|doc| doc.layer_states().to_vec())
}

fn set(ed: &Editor, step: &'static str, states: Vec<LayerState>) -> Result<(), Cancelled> {
    ed.transaction(step, move |tx| {
        tx.perform(SetLayerStates::new(step, states));
        Ok(())
    })
}

/// Ask for the name of a state that exists. `None` after saying so if there
/// are none, or the name is not one.
fn existing(ed: &Editor, prompt: &'static str) -> Result<Option<LayerState>, Cancelled> {
    let all = states(ed)?;
    if all.is_empty() {
        ed.say(key!("No layer states are saved in this drawing."));
        return Ok(None);
    }
    list_names(ed, &all);
    let name = ed.get_string(TextOptions::new(prompt))?;
    let found = ed.read(move |doc| doc.layer_state(&name).cloned().ok_or(name))?;
    match found {
        Ok(state) => Ok(Some(state)),
        Err(name) => {
            ed.say(Wording::new(
                key!("Layer state \"%{name}\" was not found."),
                &[("name", name.trim())],
            ));
            Ok(None)
        }
    }
}

fn list_names(ed: &Editor, all: &[LayerState]) {
    let names: Vec<&str> = all.iter().map(|s| s.name.as_str()).collect();
    ed.say(Wording::new(
        key!("Layer states: %{names}"),
        &[("names", &names.join(", "))],
    ));
}

fn list(ed: &Editor) -> Result<(), Cancelled> {
    let all = states(ed)?;
    if all.is_empty() {
        ed.say(key!("No layer states are saved in this drawing."));
    } else {
        list_names(ed, &all);
    }
    Ok(())
}

/// Save the layers as they are under a name, asking first before replacing a
/// state of that name.
fn save(ed: &Editor) -> Result<(), Cancelled> {
    let name = ed.get_string(TextOptions::new(key!("Enter name of new layer state")))?;
    let name = name.trim().to_owned();
    if name.is_empty() {
        ed.say(key!("A layer state needs a name."));
        return Ok(());
    }
    let (taken, layers) = {
        let probe = name.clone();
        ed.read(move |doc| {
            (
                doc.check_state_name(&probe) == Err(NameProblem::Taken),
                doc.layers().to_vec(),
            )
        })?
    };
    if taken {
        let options = Options::<String>::worded(
            key!("Layer state \"%{name}\" already exists. Overwrite it?"),
            &[("name", &name)],
        )
        .keyword("Yes", "Y")
        .keyword("No", "N")
        .default("No".to_owned());
        if ed.get_keyword(options)? != "Yes" {
            return Ok(());
        }
    }
    let new = LayerState::capture(&name, "", &layers);
    let mut all = states(ed)?;
    match all
        .iter()
        .position(|s| s.name.to_uppercase() == name.to_uppercase())
    {
        Some(i) => all[i] = new,
        None => all.push(new),
    }
    set(ed, "Save layer state", all)?;
    ed.say(Wording::new(
        key!("Layer state \"%{name}\" has been saved."),
        &[("name", &name)],
    ));
    Ok(())
}

fn restore(ed: &Editor) -> Result<(), Cancelled> {
    let Some(state) = existing(ed, key!("Enter name of layer state to restore"))? else {
        return Ok(());
    };
    let name = state.name.clone();
    let changed = ed.read(move |doc| state.restore(doc.layers()))?;
    if changed.is_empty() {
        ed.say(Wording::new(
            key!("Layers already match layer state \"%{name}\"."),
            &[("name", &name)],
        ));
        return Ok(());
    }
    ed.transaction("Restore layer state", move |tx| {
        tx.perform(ModifyLayers::new("Restore layer state", changed));
        Ok(())
    })?;
    ed.say(Wording::new(
        key!("Layer state \"%{name}\" has been restored."),
        &[("name", &name)],
    ));
    Ok(())
}

fn rename(ed: &Editor) -> Result<(), Cancelled> {
    let Some(state) = existing(ed, key!("Enter name of layer state to rename"))? else {
        return Ok(());
    };
    let new = ed.get_string(TextOptions::new(key!("Enter new name")))?;
    let new = new.trim().to_owned();
    let same_name = new.to_uppercase() == state.name.to_uppercase();
    let problem = {
        let probe = new.clone();
        ed.read(move |doc| doc.check_state_name(&probe).err())?
    };
    match problem {
        Some(NameProblem::Empty) => {
            ed.say(key!("A layer state needs a name."));
            return Ok(());
        }
        Some(NameProblem::Taken) if !same_name => {
            ed.say(Wording::new(
                key!("A layer state named \"%{name}\" already exists."),
                &[("name", &new)],
            ));
            return Ok(());
        }
        _ => {}
    }
    let mut all = states(ed)?;
    for s in &mut all {
        if s.name == state.name {
            s.name = new.clone();
        }
    }
    set(ed, "Rename layer state", all)?;
    ed.say(Wording::new(
        key!("Layer state \"%{name}\" has been renamed."),
        &[("name", &state.name)],
    ));
    Ok(())
}

fn delete(ed: &Editor) -> Result<(), Cancelled> {
    let Some(state) = existing(ed, key!("Enter name of layer state to delete"))? else {
        return Ok(());
    };
    let all: Vec<LayerState> = states(ed)?
        .into_iter()
        .filter(|s| s.name != state.name)
        .collect();
    set(ed, "Delete layer state", all)?;
    ed.say(Wording::new(
        key!("Layer state \"%{name}\" has been deleted."),
        &[("name", &state.name)],
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use loricad_commands::Reply;
    use loricad_core::{LayerId, Point};

    use super::*;
    use crate::state::AppState;

    fn text(state: &mut AppState, t: &str) {
        state.reply(Reply::Text(t.to_owned()));
        state.settle_command();
    }

    fn run(state: &mut AppState, option: &str) {
        state.start_command("-LAYERSTATE", layer_state);
        state.settle_command();
        state.answer_keyword(option);
        state.settle_command();
    }

    fn said(state: &AppState) -> String {
        state.cmdline.log.last().cloned().unwrap_or_default()
    }

    fn walls(state: &AppState) -> loricad_core::Layer {
        let doc = state.session().document();
        doc.layers()
            .iter()
            .find(|l| l.name != "0")
            .cloned()
            .unwrap()
    }

    fn drawing() -> AppState {
        let mut state = AppState::new();
        state.add_entity(loricad_core::Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 0.0),
        });
        state.new_layer();
        state
    }

    #[test]
    fn a_saved_state_is_restored_and_both_are_undo_steps() {
        let mut state = drawing();
        run(&mut state, "Save");
        text(&mut state, "Plan");
        assert_eq!(said(&state), "Layer state \"Plan\" has been saved.");
        assert_eq!(state.session().document().layer_states().len(), 1);

        let id = walls(&state).id;
        state.perform(loricad_commands::ModifyLayers::new(
            "Off",
            vec![loricad_core::Layer {
                on: false,
                locked: true,
                ..walls(&state)
            }],
        ));
        run(&mut state, "Restore");
        text(&mut state, "plan");
        assert_eq!(said(&state), "Layer state \"Plan\" has been restored.");
        let layer = walls(&state);
        assert!(layer.on && !layer.locked && layer.id == id);

        state.undo();
        assert!(!walls(&state).on, "undo takes the restore back");
        state.undo();
        state.undo();
        assert!(state.session().document().layer_states().is_empty());
    }

    #[test]
    fn saving_over_a_name_asks_and_no_keeps_the_old_state() {
        let mut state = drawing();
        run(&mut state, "Save");
        text(&mut state, "Plan");
        run(&mut state, "Save");
        text(&mut state, "PLAN");
        assert!(state.cmd_prompt().text.contains("already exists"));
        state.answer_keyword("No");
        state.settle_command();
        assert_eq!(state.session().document().layer_states().len(), 1);
    }

    #[test]
    fn rename_delete_and_unknown_names() {
        let mut state = drawing();
        run(&mut state, "Restore");
        assert_eq!(said(&state), "No layer states are saved in this drawing.");
        run(&mut state, "Save");
        text(&mut state, "Plan");
        run(&mut state, "reName");
        text(&mut state, "Plan");
        text(&mut state, "Section");
        assert_eq!(state.session().document().layer_states()[0].name, "Section");
        run(&mut state, "Restore");
        text(&mut state, "nowhere");
        assert_eq!(said(&state), "Layer state \"nowhere\" was not found.");
        run(&mut state, "Delete");
        text(&mut state, "section");
        assert!(state.session().document().layer_states().is_empty());
        assert_ne!(walls(&state).id, LayerId::DEFAULT);
    }
}
