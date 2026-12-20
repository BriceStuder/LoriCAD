//! ARRAYEDIT: change an associative array as a whole. Pick any object of it,
//! its source or one of its items, and the same options as when it was made
//! are offered, starting from the settings it has; on Enter the items are laid
//! out again (the old items are replaced, the sources stay), as one undo step.
//! The settings are the array's record (`loricad_core::ArrayRecord`).

use loricad_commands::{Answer, Cancelled, Editor, Options, Picked};
use loricad_core::ArrayShape;
use loricad_ui::key;

use crate::array_cmd::{polar_with, rect_with};
use crate::array_path::path_with;
use crate::defaults::EditorDefaults;

/// ARRAYEDIT: pick an object of an array (or have one selected).
pub fn array_edit(ed: &mut Editor) -> Result<(), Cancelled> {
    let id = match ed.pickset() {
        [one] => *one,
        _ => {
            let options = Options::<Picked>::new(key!("Select array")).allow_empty();
            match ed.ask_object(options)? {
                Answer::Value(Picked { id, .. }) => id,
                _ => return Ok(()),
            }
        }
    };
    edit_array(ed, id)
}

/// ARRAYEDIT on the array that holds the object `id`.
pub(crate) fn edit_array(ed: &mut Editor, id: loricad_core::EntityId) -> Result<(), Cancelled> {
    let result = edit_found(ed, id);
    ed.defaults()
        .array_first
        .change(|f| *f = Default::default());
    result
}

fn edit_found(ed: &mut Editor, id: loricad_core::EntityId) -> Result<(), Cancelled> {
    let found = ed.read(move |doc| {
        doc.array_holding(id).cloned().map(|record| {
            let alive = record.sources.iter().any(|s| doc.object(*s).is_some());
            (record, alive)
        })
    })?;
    let Some((record, alive)) = found else {
        ed.say(key!("That object is not part of an associative array."));
        return Ok(());
    };
    if !alive {
        ed.say(key!("The source objects of the array are gone."));
        return Ok(());
    }
    let sources = record.sources.clone();
    match record.shape {
        ArrayShape::Rectangular { .. } => rect_with(ed, sources, Some(record)),
        ArrayShape::Polar { .. } => polar_with(ed, sources, Some(record)),
        ArrayShape::Path { .. } => path_with(ed, sources, Some(record)),
    }
}

#[cfg(test)]
mod tests {
    use loricad_commands::Reply;
    use loricad_core::{Entity, EntityId, Point};

    use super::*;
    use crate::array_cmd::array_rect;
    use crate::state::AppState;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn square() -> Entity {
        Entity::Rectangle {
            min: p(0.0, 0.0),
            max: p(2.0, 2.0),
        }
    }

    fn ids(state: &AppState) -> Vec<EntityId> {
        state
            .session()
            .document()
            .objects()
            .iter()
            .map(|o| o.id)
            .collect()
    }

    fn reply(state: &mut AppState, replies: &[Reply]) {
        for r in replies {
            state.reply(r.clone());
            state.settle_command();
        }
    }

    /// A square arrayed 3 across and 2 up, 5 apart.
    fn arrayed() -> AppState {
        let mut state = AppState::new();
        state.add_entity(square());
        state.select_all();
        state.start_command("ARRAYRECT", array_rect);
        state.settle_command();
        reply(
            &mut state,
            &[
                Reply::Keyword("COUnt".into()),
                Reply::Number(3.0),
                Reply::Number(2.0),
                Reply::Keyword("Spacing".into()),
                Reply::Number(5.0),
                Reply::Number(5.0),
                Reply::Enter,
            ],
        );
        state
    }

    #[test]
    fn making_an_array_records_it_in_one_undo_step() {
        let mut state = arrayed();
        let now = ids(&state);
        assert_eq!(now.len(), 6);
        let doc = state.session().document();
        assert_eq!(doc.arrays().len(), 1);
        let record = &doc.arrays()[0];
        assert_eq!(record.sources, [now[0]]);
        assert_eq!(record.items.len(), 5);
        assert!(matches!(
            record.shape,
            ArrayShape::Rectangular {
                columns: 3,
                rows: 2,
                ..
            }
        ));
        state.undo();
        assert!(state.session().document().arrays().is_empty());
        assert_eq!(ids(&state).len(), 1);
        state.redo();
        assert_eq!(state.session().document().arrays().len(), 1);
    }

    #[test]
    fn editing_lays_the_items_out_again_and_keeps_the_sources() {
        let mut state = arrayed();
        let source = ids(&state)[0];
        // Pick one of the copies: the whole array comes up.
        let item = state.session().document().arrays()[0].items[2];
        state.start_command("ARRAYEDIT", array_edit);
        state.settle_command();
        state.answer_object(p(0.0, 0.0), Some(item), false);
        state.settle_command();
        // Starting from 3 by 2: make it 2 across and 1 up.
        reply(
            &mut state,
            &[
                Reply::Keyword("COUnt".into()),
                Reply::Number(2.0),
                Reply::Number(1.0),
                Reply::Enter,
            ],
        );
        assert!(!state.command_running());
        let now = ids(&state);
        assert_eq!(now.len(), 2, "the source and one item");
        assert!(now.contains(&source));
        let record = &state.session().document().arrays()[0];
        assert!(matches!(
            record.shape,
            ArrayShape::Rectangular {
                columns: 2,
                rows: 1,
                ..
            }
        ));
        assert_eq!(record.items.len(), 1);
        // One undo step brings the old layout back, record and all.
        state.undo();
        assert_eq!(ids(&state).len(), 6);
        assert!(matches!(
            state.session().document().arrays()[0].shape,
            ArrayShape::Rectangular {
                columns: 3,
                rows: 2,
                ..
            }
        ));
    }

    #[test]
    fn picking_one_object_selects_the_whole_array_and_erasing_it_takes_the_record_too() {
        let registry = crate::commands::build_registry();
        let mut state = arrayed();
        let item = state.session().document().arrays()[0].items[1];
        state.click_select(Some(item), false);
        assert_eq!(state.selection().len(), 6, "all of the array");
        registry.execute("modify.erase", &mut state).unwrap();
        state.settle_command();
        assert!(state.session().document().is_empty());
        assert!(state.session().document().arrays().is_empty());
        state.undo();
        assert_eq!(ids(&state).len(), 6);
        assert_eq!(state.session().document().arrays().len(), 1);
    }

    #[test]
    fn an_erased_item_stays_erased_through_an_edit_until_reset_brings_it_back() {
        let mut state = arrayed();
        let doc = state.session().document();
        let (gone, kept) = (doc.arrays()[0].items[1], doc.arrays()[0].items[2]);
        state.perform(loricad_commands::RemoveEntities::new(vec![gone]));
        let record = state.session().document().arrays()[0].clone();
        assert_eq!(record.items.len(), 4);
        assert_eq!(record.overrides.len(), 1, "the erased item is remembered");
        assert_eq!(record.item_index(kept), Some(3));
        // An edit leaves it erased.
        state.start_command("ARRAYEDIT", array_edit);
        state.settle_command();
        state.answer_object(p(0.0, 0.0), Some(kept), false);
        state.settle_command();
        let ask = state.waiting().unwrap();
        assert!(ask.keywords.iter().any(|k| k.label == "RESet"));
        reply(&mut state, &[Reply::Enter]);
        assert_eq!(ids(&state).len(), 5);
        // Reset brings it back.
        state.start_command("ARRAYEDIT", array_edit);
        state.settle_command();
        state.answer_object(p(0.0, 0.0), Some(kept), false);
        state.settle_command();
        reply(&mut state, &[Reply::Keyword("RESet".into()), Reply::Enter]);
        assert_eq!(ids(&state).len(), 6);
        let record = &state.session().document().arrays()[0];
        assert!(record.overrides.is_empty());
        assert_eq!(record.items.len(), 5);
    }

    #[test]
    fn a_keyword_typed_at_the_grip_prompt_through_dynamic_input_is_taken() {
        let mut state = arrayed();
        let doc = state.session().document();
        let (gone, kept) = (doc.arrays()[0].items[1], doc.arrays()[0].items[2]);
        state.perform(loricad_commands::RemoveEntities::new(vec![gone]));
        state.start_command("ARRAYEDIT", array_edit);
        state.settle_command();
        state.answer_object(p(0.0, 0.0), Some(kept), false);
        state.settle_command();
        // As the field submits it: typed in X, with the pointer over the canvas.
        let input = &mut state.docs[state.active].dynamic_input;
        input.cursor = Some(p(12.0, 8.0));
        input.begin(crate::dynamic_input::Field::X);
        input.draft = "RESet".into();
        state.commit_dynamic_input();
        state.settle_command();
        reply(&mut state, &[Reply::Enter]);
        assert_eq!(ids(&state).len(), 6, "Reset brought the erased item back");
    }

    #[test]
    fn ctrl_click_picks_one_item_and_erasing_it_is_remembered_by_the_array() {
        let registry = crate::commands::build_registry();
        let mut state = arrayed();
        let item = state.session().document().arrays()[0].items[1];
        state.click_select(None, false);
        state.click_select_one(item, false);
        assert_eq!(state.selection().len(), 1);
        registry.execute("modify.erase", &mut state).unwrap();
        state.settle_command();
        let doc = state.session().document();
        assert_eq!(doc.len(), 5);
        assert_eq!(doc.arrays()[0].items.len(), 4);
        assert_eq!(doc.arrays()[0].overrides.len(), 1);
        state.undo();
        let doc = state.session().document();
        assert_eq!(doc.len(), 6);
        assert!(doc.arrays()[0].overrides.is_empty());
    }

    #[test]
    fn replacing_the_item_swaps_the_objects_in_every_item_in_one_undo_step() {
        let mut state = arrayed();
        let doc = state.session().document();
        let (old, item) = (doc.arrays()[0].sources[0], doc.arrays()[0].items[0]);
        state.add_entity(Entity::Circle {
            center: p(50.0, 50.0),
            radius: 1.0,
        });
        let id = *ids(&state).last().unwrap();
        state.start_command("ARRAYEDIT", array_edit);
        state.settle_command();
        state.answer_object(p(0.0, 0.0), Some(item), false);
        state.settle_command();
        reply(&mut state, &[Reply::Keyword("REPlace item".into())]);
        reply(&mut state, &[Reply::Selection(vec![id])]);
        state.answer_point(p(50.0, 50.0));
        state.settle_command();
        reply(&mut state, &[Reply::Enter]);
        let doc = state.session().document();
        let record = &doc.arrays()[0];
        assert_eq!(record.sources, [id]);
        assert_eq!(record.items.len(), 5);
        assert!(doc.get(old).is_none(), "the old objects are erased");
        assert_eq!(doc.len(), 6, "a circle in each of the six places");
        let centres: Vec<_> = doc
            .objects()
            .iter()
            .filter_map(|o| match o.entity {
                Entity::Circle { center, .. } => Some((center.x, center.y)),
                _ => None,
            })
            .collect();
        assert_eq!(centres.len(), 6);
        assert!(centres.contains(&(1.0, 1.0)), "{centres:?}");
        assert!(centres.contains(&(11.0, 6.0)), "{centres:?}");
        state.undo();
        let doc = state.session().document();
        assert_eq!(doc.len(), 7, "the square array and the circle");
        assert!(doc.get(old).is_some());
        assert_ne!(doc.arrays()[0].sources, [id]);
    }

    #[test]
    fn exploding_an_array_leaves_its_objects_as_they_are() {
        let mut state = arrayed();
        state.select_all();
        state.start_command("EXPLODE", crate::explode::explode_objects);
        state.settle_command();
        assert!(state.session().document().arrays().is_empty());
        // The rectangles stay: exploding the array is not exploding them.
        assert_eq!(ids(&state).len(), 6);
        state.undo();
        assert_eq!(state.session().document().arrays().len(), 1);
    }

    #[test]
    fn an_object_outside_any_array_is_refused_and_so_is_one_whose_sources_were_erased() {
        let mut state = AppState::new();
        state.add_entity(square());
        state.start_command("ARRAYEDIT", array_edit);
        state.settle_command();
        let id = ids(&state)[0];
        state.answer_object(p(0.0, 0.0), Some(id), false);
        state.settle_command();
        assert!(state
            .cmdline
            .log
            .iter()
            .any(|l| l.contains("not part of an associative array")));
        let mut state = arrayed();
        let source = ids(&state)[0];
        let item = state.session().document().arrays()[0].items[0];
        state.perform(loricad_commands::RemoveEntities::new(vec![source]));
        state.start_command("ARRAYEDIT", array_edit);
        state.settle_command();
        state.answer_object(p(0.0, 0.0), Some(item), false);
        state.settle_command();
        assert!(state
            .cmdline
            .log
            .iter()
            .any(|l| l.contains("not part of an associative array")));
        assert!(state.session().document().arrays().is_empty());
    }

    #[test]
    fn with_associativity_off_no_record_is_made() {
        let mut state = AppState::new();
        state.defaults().array_plain.change(|plain| *plain = true);
        state.add_entity(square());
        state.select_all();
        state.start_command("ARRAYRECT", array_rect);
        state.settle_command();
        reply(&mut state, &[Reply::Enter]);
        assert!(ids(&state).len() > 1);
        assert!(state.session().document().arrays().is_empty());
    }

    #[test]
    fn a_polar_array_is_edited_from_its_own_centre_without_asking_for_it_again() {
        let mut state = AppState::new();
        state.add_entity(square());
        state.select_all();
        state.start_command("ARRAYPOLAR", crate::array_cmd::array_polar);
        state.settle_command();
        state.answer_point(p(10.0, 0.0));
        state.settle_command();
        reply(&mut state, &[Reply::Enter]);
        assert_eq!(ids(&state).len(), 6);
        let item = state.session().document().arrays()[0].items[0];
        state.start_command("ARRAYEDIT", array_edit);
        state.settle_command();
        state.answer_object(p(0.0, 0.0), Some(item), false);
        state.settle_command();
        assert!(
            state
                .cmd_prompt()
                .text
                .contains("Select grip to edit array"),
            "no centre is asked for: {}",
            state.cmd_prompt().text
        );
        reply(
            &mut state,
            &[
                Reply::Keyword("Items".into()),
                Reply::Number(4.0),
                Reply::Enter,
            ],
        );
        assert_eq!(ids(&state).len(), 4);
        let ArrayShape::Polar { center, items, .. } = state.session().document().arrays()[0].shape
        else {
            panic!()
        };
        assert_eq!((center, items), (p(10.0, 0.0), 4));
    }

    #[test]
    fn a_path_array_follows_its_path_when_the_path_is_changed_and_undo_takes_both_back() {
        let mut state = AppState::new();
        state.add_entity(Entity::Rectangle {
            min: p(0.0, 0.0),
            max: p(1.0, 1.0),
        });
        state.add_entity(Entity::Line {
            start: p(0.0, 10.0),
            end: p(20.0, 10.0),
        });
        let (square, line) = {
            let o = state.session().document().objects();
            (o[0].id, o[1].id)
        };
        state.click_select(Some(square), false);
        state.start_command("ARRAYPATH", crate::array_path::array_path);
        state.settle_command();
        state.answer_object(p(1.0, 10.0), Some(line), false);
        state.settle_command();
        reply(
            &mut state,
            &[
                Reply::Keyword("Items".into()),
                Reply::Number(5.0),
                Reply::Enter,
                Reply::Enter,
            ],
        );
        let top = |state: &AppState| {
            let doc = state.session().document();
            let tops = (doc.objects().iter())
                .filter(|o| !matches!(o.entity, Entity::Line { .. }))
                .map(|o| o.bounds().max.y);
            tops.fold(f64::MIN, f64::max)
        };
        let before = top(&state);
        let old_items = state.session().document().arrays()[0].items.clone();
        state.perform(loricad_commands::ModifyEntities::new(
            "Tilt path",
            vec![(
                line,
                Entity::Line {
                    start: p(0.0, 10.0),
                    end: p(20.0, 30.0),
                },
            )],
        ));
        assert!(top(&state) > before + 10.0, "{before} {}", top(&state));
        let doc = state.session().document();
        assert_eq!(doc.arrays()[0].items.len(), 4);
        assert_ne!(doc.arrays()[0].items, old_items, "the copies are new");
        state.undo();
        assert!((top(&state) - before).abs() < 1e-9);
        assert_eq!(state.session().document().arrays()[0].items, old_items);
    }

    #[test]
    fn a_two_point_tangent_turns_the_items_and_the_array_remembers_it() {
        let mut state = AppState::new();
        state.add_entity(Entity::Rectangle {
            min: p(0.0, 0.0),
            max: p(1.0, 1.0),
        });
        state.add_entity(Entity::Line {
            start: p(0.0, 10.0),
            end: p(20.0, 10.0),
        });
        let (square, line) = {
            let o = state.session().document().objects();
            (o[0].id, o[1].id)
        };
        state.click_select(Some(square), false);
        state.start_command("ARRAYPATH", crate::array_path::array_path);
        state.settle_command();
        state.answer_object(p(1.0, 10.0), Some(line), false);
        state.settle_command();
        reply(
            &mut state,
            &[
                Reply::Keyword("Items".into()),
                Reply::Number(5.0),
                Reply::Enter,
                Reply::Keyword("TAngent direction".into()),
                Reply::Keyword("2points".into()),
            ],
        );
        state.answer_point(p(0.0, 0.0));
        state.settle_command();
        state.answer_point(p(0.0, 1.0));
        state.settle_command();
        reply(&mut state, &[Reply::Enter]);
        let doc = state.session().document();
        let tangent = match doc.arrays()[0].shape {
            ArrayShape::Path { tangent, .. } => tangent,
            _ => None,
        };
        assert!((tangent.unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        // The second item, turned a quarter round about the path's start.
        let second = doc.object(doc.arrays()[0].items[0]).unwrap().bounds();
        let centre = p(
            (second.min.x + second.max.x) / 2.0,
            (second.min.y + second.max.y) / 2.0,
        );
        assert!((centre.x + 4.5).abs() < 1e-9 && (centre.y - 9.5).abs() < 1e-9);
    }

    #[test]
    fn filling_the_path_makes_the_count_follow_its_length() {
        let mut state = AppState::new();
        state.add_entity(Entity::Rectangle {
            min: p(0.0, 0.0),
            max: p(1.0, 1.0),
        });
        state.add_entity(Entity::Line {
            start: p(0.0, 10.0),
            end: p(20.0, 10.0),
        });
        let (square, line) = {
            let o = state.session().document().objects();
            (o[0].id, o[1].id)
        };
        state.click_select(Some(square), false);
        state.start_command("ARRAYPATH", crate::array_path::array_path);
        state.settle_command();
        state.answer_object(p(1.0, 10.0), Some(line), false);
        state.settle_command();
        reply(
            &mut state,
            &[
                Reply::Keyword("Items".into()),
                Reply::Number(5.0),
                Reply::Keyword("Fill entire path".into()),
                Reply::Enter,
            ],
        );
        let record = &state.session().document().arrays()[0];
        assert!(matches!(
            record.shape,
            ArrayShape::Path {
                fill_path: true,
                ..
            }
        ));
        assert_eq!(record.items.len(), 4, "five places, the first the square");
        state.perform(loricad_commands::ModifyEntities::new(
            "Lengthen",
            vec![(
                line,
                Entity::Line {
                    start: p(0.0, 10.0),
                    end: p(40.0, 10.0),
                },
            )],
        ));
        assert_eq!(state.session().document().arrays()[0].items.len(), 8);
    }

    #[test]
    fn a_path_array_follows_its_curve_again_and_says_when_the_curve_is_gone() {
        let mut state = AppState::new();
        state.add_entity(Entity::Rectangle {
            min: p(0.0, 0.0),
            max: p(1.0, 1.0),
        });
        state.add_entity(Entity::Line {
            start: p(0.0, 10.0),
            end: p(20.0, 10.0),
        });
        let (square, line) = {
            let o = state.session().document().objects();
            (o[0].id, o[1].id)
        };
        state.click_select(Some(square), false);
        state.start_command("ARRAYPATH", crate::array_path::array_path);
        state.settle_command();
        state.answer_object(p(1.0, 10.0), Some(line), false);
        state.settle_command();
        reply(
            &mut state,
            &[
                Reply::Keyword("Items".into()),
                Reply::Number(5.0),
                Reply::Enter,
                Reply::Enter,
            ],
        );
        let squares = |state: &AppState| {
            state
                .session()
                .document()
                .objects()
                .iter()
                .filter(|o| matches!(o.entity, Entity::Rectangle { .. }))
                .count()
        };
        assert_eq!(squares(&state), 5);
        let item = state.session().document().arrays()[0].items[0];
        state.start_command("ARRAYEDIT", array_edit);
        state.settle_command();
        state.answer_object(p(5.0, 0.0), Some(item), false);
        state.settle_command();
        reply(
            &mut state,
            &[
                Reply::Keyword("Method".into()),
                Reply::Keyword("Divide".into()),
                Reply::Keyword("Items".into()),
                Reply::Number(3.0),
                Reply::Enter,
            ],
        );
        assert_eq!(squares(&state), 3);
        // Erase the path, and the array can no longer be laid out along it.
        state.perform(loricad_commands::RemoveEntities::new(vec![line]));
        let item = state.session().document().arrays()[0].items[0];
        state.start_command("ARRAYEDIT", array_edit);
        state.settle_command();
        state.answer_object(p(0.0, 0.0), Some(item), false);
        state.settle_command();
        assert!(state
            .cmdline
            .log
            .iter()
            .any(|l| l.contains("path curve of the array is gone")));
    }
}
