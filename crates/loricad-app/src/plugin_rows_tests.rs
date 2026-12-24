use loricad_commands::SetExt;
use loricad_core::{Entity, Point};
use serde_json::json;

use super::*;
use crate::plugins::{Manifest, Plugin, Source};

/// A plugin called `id` whose "pipe" has a size, a count and a tick.
fn plugin(id: &str) -> Plugin {
    let text = format!(
        r#"
id = "{id}"
name = "{id}"
version = "1"
api = 1
entry = "main.py"
[[object]]
type = "pipe"
name = "Pipe of {id}"
data_version = 2
[[object.field]]
key = "size"
label = "Size"
kind = "choice"
choices = ["S", "L"]
[[object.field]]
key = "count"
label = "Count"
kind = "number"
[[object]]
type = "plain"
name = "Plain"
"#
    );
    Plugin {
        id: id.into(),
        dir: std::path::PathBuf::new(),
        source: Source::User,
        manifest: Manifest::parse(&text),
    }
}

/// Three lines, with plugins "a" and "b" known and not running.
fn setup() -> (AppState, [EntityId; 3]) {
    let mut state = AppState::new();
    let automation = &mut state.automation;
    let known = [plugin("a"), plugin("b")];
    assert!(known.iter().all(|p| p.manifest.is_ok()));
    (automation.plugin_objects).update(&known, &automation.plugin_hub);
    for y in 0..3 {
        state.add_entity(Entity::Line {
            start: Point::new(0.0, f64::from(y)),
            end: Point::new(9.0, f64::from(y)),
        });
    }
    let objects = state.session().document().objects();
    let ids = [0, 1, 2].map(|i| objects[i].id);
    (state, ids)
}

fn tag(state: &mut AppState, id: EntityId, owner: &str, kind: &str, data: Value, version: u32) {
    let entry = ExtEntry {
        object_type: Some(kind.into()),
        data_version: version,
        ..ExtEntry::untyped(data.to_string())
    };
    state.perform(SetExt::new(id, owner, Some(entry)));
}

fn sections(state: &AppState, ids: &[EntityId]) -> Vec<Section> {
    let document = state.session().document();
    sections_of(&state.automation.plugin_objects, document, ids)
}

#[test]
fn rows_show_what_the_objects_share_and_say_when_they_differ() {
    let (mut state, [a, b, plain]) = setup();
    tag(
        &mut state,
        a,
        "a",
        "pipe",
        json!({"size": "S", "count": 2}),
        2,
    );
    tag(
        &mut state,
        b,
        "a",
        "pipe",
        json!({"size": "L", "count": 2}),
        1,
    );
    let [section] = &sections(&state, &[a, b])[..] else {
        panic!("one section")
    };
    assert_eq!((section.kind, section.newer), ("a:pipe", false));
    assert_eq!(section.rows[0].value, Shared::Varies);
    assert_eq!(section.rows[1].value, Shared::Same(json!(2)));
    assert!(section.rows.iter().all(|r| r.fits));
    assert!(sections(&state, &[a, plain]).is_empty());
    assert!(sections(&state, &[]).is_empty());
}

#[test]
fn data_that_is_not_as_declared_can_be_seen_but_not_changed() {
    let (mut state, [a, b, _]) = setup();
    tag(&mut state, a, "a", "pipe", json!({"count": "many"}), 3);
    let section = &sections(&state, &[a])[0];
    assert!(section.newer);
    assert_eq!(section.rows[0].value, Shared::Missing);
    assert_eq!(section.rows[1].value, Shared::Same(json!("many")));
    assert!(section.rows.iter().all(|r| !r.fits));
    tag(&mut state, b, "a", "pipe", json!([1]), 1);
    assert_eq!(sections(&state, &[b])[0].rows[0].value, Shared::Missing);
}

#[test]
fn an_object_two_plugins_use_shows_both_and_is_the_first_ones() {
    let (mut state, [a, b, c]) = setup();
    tag(&mut state, a, "b", "pipe", json!({}), 1);
    tag(&mut state, a, "a", "pipe", json!({}), 1);
    tag(&mut state, b, "a", "plain", json!({}), 1);
    tag(&mut state, c, "a", "unheard_of", json!({}), 1);
    let kinds: Vec<_> = sections(&state, &[a]).iter().map(|s| s.kind).collect();
    assert_eq!(kinds, ["a:pipe", "b:pipe"]);
    assert!(sections(&state, &[b]).is_empty(), "it has no fields");
    let document = state.session().document();
    let catalogue = &state.automation.plugin_objects;
    let group = |id| Group::of(catalogue, document, document.object(id).unwrap());
    assert_eq!(group(a), Group::Type("a:pipe"));
    assert_eq!(group(b), Group::Type("a:plain"));
    assert_eq!(group(c), Group::Kind(loricad_core::EntityKind::Line));
}

#[test]
fn a_change_keeps_the_rest_of_the_data_and_its_version() {
    let (state, _) = setup();
    let kind = state.automation.plugin_objects.get("a:pipe").unwrap();
    let entry = ExtEntry {
        data_version: 1,
        ..ExtEntry::untyped(r#"{"count":2,"other":[1],"size":"S"}"#)
    };
    let new = with_value(&entry, &kind.decl.field[0], &json!("L")).unwrap();
    let data: Value = serde_json::from_str(&new.data).unwrap();
    assert_eq!(data, json!({"count": 2, "other": [1], "size": "L"}));
    assert_eq!(new.data_version, 1);
    assert_eq!(with_value(&entry, &kind.decl.field[0], &json!("S")), None);
}

#[test]
fn the_catalogue_changes_only_with_the_plugins() {
    let (mut state, _) = setup();
    let automation = &mut state.automation;
    let before = automation.plugin_objects.stamp();
    let hub = Arc::clone(&automation.plugin_hub);
    (automation.plugin_objects).update(&[plugin("a"), plugin("b")], &hub);
    assert_eq!(automation.plugin_objects.stamp(), before);
    automation.plugin_objects.update(&[plugin("b")], &hub);
    assert_ne!(automation.plugin_objects.stamp(), before);
    assert!(automation.plugin_objects.get("a:pipe").is_none());
}
