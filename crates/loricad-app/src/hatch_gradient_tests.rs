use std::collections::HashMap;

use loricad_core::hatch::{HatchFill, HatchStyle};
use loricad_core::{Entity, HatchEntity, Point};

use super::*;
use crate::hatch_cmd::hatch_objects;
use crate::hatch_edit::hatch_edit;
use crate::hatch_fill_cmd::gradient_objects;
use crate::hatch_memory::Memory;

#[derive(Default)]
struct Saved(HashMap<String, String>);

impl eframe::Storage for Saved {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

fn square() -> Entity {
    Entity::Rectangle {
        min: Point::new(0.0, 0.0),
        max: Point::new(10.0, 10.0),
    }
}

fn the_hatch(state: &AppState) -> HatchEntity {
    let objects = state.session().document().objects();
    objects
        .iter()
        .find_map(|o| match &o.entity {
            Entity::Hatch(h) => Some((**h).clone()),
            _ => None,
        })
        .expect("a hatch")
}

fn gradient_of(h: &HatchEntity) -> HatchGradient {
    match &h.fill {
        HatchFill::Gradient(g) => g.clone(),
        other => panic!("not a gradient: {other:?}"),
    }
}

/// Runs `command` over a square and answers it with `steps`: a keyword
/// (`!Word`) or typed text.
fn run(
    command: fn(&mut loricad_commands::Editor) -> Result<(), loricad_commands::Cancelled>,
    steps: &[&str],
) -> AppState {
    let mut state = AppState::new();
    state.add_entity(square());
    state.select_all();
    state.start_command("Hatch", command);
    state.settle_command();
    answer(&mut state, steps);
    state
}

fn answer(state: &mut AppState, steps: &[&str]) {
    for step in steps {
        match step.strip_prefix('!') {
            Some(word) => state.answer_keyword(word),
            None if step.is_empty() => state.answer_enter(),
            None => assert!(state.answer_typed(step), "{step} was not taken"),
        }
        state.settle_command();
    }
}

#[test]
fn names_colours_and_packing() {
    assert_eq!(kind_named("gr_invcyl"), Some(2));
    assert_eq!(kind_named("INVCURVED"), Some(8));
    assert_eq!(kind_named("Inverted hemispherical"), Some(6));
    assert_eq!(kind_named("ANSI31"), None);
    assert_eq!(parse_rgb("RGB 000,000,255"), Some([0, 0, 255]));
    assert_eq!(parse_rgb("yellow"), Some([255, 255, 0]));
    assert_eq!(parse_rgb("10,20,30"), Some([10, 20, 30]));
    assert_eq!(parse_rgb("bylayer"), None);
    assert_eq!(rgb_text([1, 2, 3]), "RGB 001,002,003");
    assert_eq!(unpacked(packed([12, 34, 56])), Some([12, 34, 56]));
    assert_eq!(unpacked(-1.0), None);
}

#[test]
fn the_settings_survive_a_restart() {
    let before = GradientMemory {
        kind: 4,
        angle: 0.5,
        colors: [[10, 20, 30], [200, 100, 0]],
        one_color: true,
        tint: 0.25,
        centered: false,
    };
    let mut saved = Saved::default();
    save(&before, &mut saved);
    assert_eq!(load(&saved), before);
    use eframe::Storage;
    saved.set_string("hatch_gradient_tint", "3".into());
    saved.set_string("hatch_gradient_kind", "nosuch".into());
    let after = load(&saved);
    assert_eq!((after.kind, after.tint), (0, 1.0));
}

#[test]
fn the_system_variables_read_and_set_the_settings() {
    let table = crate::sysvars::table();
    let mut state = AppState::new();
    table.set("GFNAME", "3", &mut state).unwrap();
    table.set("GFANG", "90", &mut state).unwrap();
    table.set("GFCLR1", "red", &mut state).unwrap();
    table.set("GFCLRSTATE", "0", &mut state).unwrap();
    table.set("GFCLRLUM", "0.5", &mut state).unwrap();
    table.set("GFSHIFT", "1", &mut state).unwrap();
    let g = state.defaults().hatch.get().gradient;
    assert_eq!(
        (g.kind, g.colors[0], g.one_color, g.tint, g.centered),
        (2, [255, 0, 0], true, 0.5, false)
    );
    assert!((g.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    assert_eq!(
        table.get("GFCLR1", &state),
        Ok(Value::Text("RGB 255,000,000".into()))
    );
    assert!(table.set("GFCLR2", "nocolour", &mut state).is_err());
    assert!(table.set("GFNAME", "10", &mut state).is_err());
    // HPNAME takes a gradient by its gallery name, and says it back.
    table.set("HPNAME", "gr_spher", &mut state).unwrap();
    assert_eq!(state.defaults().hatch.get().fill, FillChoice::Gradient(3));
    assert_eq!(table.get("GFNAME", &state), Ok(Value::Int(4)));
    assert_eq!(
        table.get("HPNAME", &state),
        Ok(Value::Text("GR_SPHER".into()))
    );
}

#[test]
fn one_colour_gradients_take_their_second_colour_from_the_tint() {
    let m = GradientMemory {
        one_color: true,
        tint: 1.0,
        colors: [[0, 0, 255], [1, 2, 3]],
        ..GradientMemory::default()
    };
    let g = m.gradient(0.0);
    assert_eq!(g.colors, vec![(0.0, [0, 0, 255]), (1.0, [255, 255, 255])]);
    assert_eq!(
        GradientMemory::of(&g),
        GradientMemory {
            colors: [[0, 0, 255]; 2],
            ..m
        }
    );
}

#[test]
fn hatch_takes_a_gradient_and_its_options() {
    let state = run(
        hatch_objects,
        &[
            "!Pattern",
            "gradient",
            "!Inverted cylinder",
            "!Angle",
            "30",
            "!Colors",
            "!Two colors",
            "red",
            "0,128,0",
            "!Centered",
            "!No",
            "!Style",
            "!Outer",
            "",
        ],
    );
    let h = the_hatch(&state);
    let g = gradient_of(&h);
    assert_eq!(g.name, "INVCYLINDER");
    assert!((g.angle - 30f64.to_radians()).abs() < 1e-9);
    assert_eq!(g.colors, vec![(0.0, [255, 0, 0]), (1.0, [0, 128, 0])]);
    assert_eq!((g.shift, g.one_color), (1.0, false));
    assert_eq!(h.style, HatchStyle::Outer);
    // Remembered for the next HATCH.
    let m = state.defaults().hatch.get();
    assert_eq!(m.fill, FillChoice::Gradient(2));
    assert!(!m.gradient.centered);
}

#[test]
fn a_gallery_name_at_the_pattern_prompt_is_a_gradient() {
    let state = run(
        hatch_objects,
        &[
            "!Pattern",
            "GR_HEMISP",
            "!Colors",
            "!One color",
            "blue",
            "0.25",
            "",
        ],
    );
    let g = gradient_of(&the_hatch(&state));
    assert_eq!(g.name, "HEMISPHERICAL");
    assert!(g.one_color);
    assert_eq!(g.colors[1].1, tinted([0, 0, 255], 0.25));
}

#[test]
fn gradient_starts_hatch_with_the_last_gradient_kind() {
    let mut state = AppState::new();
    state
        .defaults()
        .hatch
        .change(|m: &mut Memory| m.gradient.kind = 7);
    state.add_entity(square());
    state.select_all();
    state.start_command("Gradient", gradient_objects);
    state.settle_command();
    answer(&mut state, &[""]);
    assert_eq!(gradient_of(&the_hatch(&state)).name, "CURVED");
}

#[test]
fn hatchedit_changes_a_gradient_and_leaves_hatch_settings_alone() {
    let mut state = run(gradient_objects, &[""]);
    assert_eq!(gradient_of(&the_hatch(&state)).name, "LINEAR");
    state
        .defaults()
        .hatch
        .change(|m| m.set_fill(FillChoice::Solid));
    let id = state
        .session()
        .document()
        .objects()
        .iter()
        .find(|o| matches!(o.entity, Entity::Hatch(_)))
        .map(|o| o.id)
        .unwrap();
    state.select_ids([id], false);
    state.start_command("HATCHEDIT", hatch_edit);
    state.settle_command();
    answer(
        &mut state,
        &[
            "!Gradient",
            "!Spherical",
            "!Colors",
            "!Two colors",
            "",
            "magenta",
            "",
        ],
    );
    let g = gradient_of(&the_hatch(&state));
    assert_eq!(g.name, "SPHERICAL");
    assert_eq!(g.colors, vec![(0.0, [0, 0, 255]), (1.0, [255, 0, 255])]);
    assert_eq!(state.defaults().hatch.get().fill, FillChoice::Solid);
}
