//! The data of `pid`'s objects changed by the user: in the Properties panel,
//! and by editing what the plugin draws from it.

use loricad_commands::{ModifyEntities, SetExt};
use loricad_core::{EntityId, ExtEntry};

use super::pid::{assert_in_the_middle, last_pair, pid_rig, points_of, tag_of, values_of, Pick};
use super::*;
use crate::plugin_rows::FieldEdit;

fn edit(kind: &'static str, key: &str, typed: &str) -> FieldEdit {
    FieldEdit {
        kind,
        key: key.into(),
        typed: typed.into(),
    }
}

impl Rig {
    fn place_valve(&mut self, x: f64, size: &'static str) -> EntityId {
        self.type_command("PIDVALVE");
        self.answer(&[Pick::At(Point::new(x, 0.0)), Pick::Word(size)]);
        self.state.session().document().objects().last().unwrap().id
    }

    fn draw_line(&mut self) -> (EntityId, EntityId) {
        self.type_command("PIDLINE");
        self.answer(&[
            Pick::At(Point::new(0.0, 0.0)),
            Pick::At(Point::new(40.0, 0.0)),
        ]);
        last_pair(self)
    }

    /// Change a field of the selected objects and wait for the review.
    fn set_field(&mut self, edit: &FieldEdit) {
        self.state.set_plugin_field(edit, None);
        self.settle_reviews();
    }

    fn entry(&self, id: EntityId) -> &ExtEntry {
        let doc = self.state.session().document();
        doc.ext_entry(id, "plug").expect("tagged")
    }

    fn data(&self, id: EntityId) -> serde_json::Value {
        serde_json::from_str(&self.entry(id).data).unwrap()
    }

    /// The valve's TAG and SIZE texts.
    fn texts(&self, id: EntityId) -> [String; 2] {
        let doc = self.state.session().document();
        let values = values_of(doc.get(id).unwrap());
        [values[0].1.clone(), values[1].1.clone()]
    }

    fn marked(&self, id: EntityId) -> bool {
        self.state.session().document().is_unreviewed(id, "plug")
    }

    fn has_said(&self, text: &str) -> bool {
        self.said().iter().any(|l| l.contains(text))
    }
}

#[test]
fn stage_6_a_size_changed_in_properties_redraws_the_valve_in_one_undo_step() {
    let Some(mut rig) = pid_rig("prop1") else {
        return;
    };
    let valve = rig.place_valve(0.0, "DN50");
    rig.select_only(&[valve]);
    rig.set_field(&edit("plug:valve", "size", "DN80"));
    assert_eq!(rig.texts(valve), ["V-1", "DN80"], "{:?}", rig.said());
    assert_eq!(rig.data(valve)["size"], "DN80");
    assert!(!rig.marked(valve));
    rig.state.undo();
    assert_eq!(rig.texts(valve), ["V-1", "DN50"]);
    assert_eq!(rig.data(valve)["size"], "DN50");

    // Not one of the choices.
    rig.set_field(&edit("plug:valve", "size", "DN81"));
    assert_eq!(rig.data(valve)["size"], "DN50");

    // With the plugin off nothing can be changed.
    rig.runner.stop("plug");
    rig.set_field(&edit("plug:valve", "size", "DN80"));
    assert_eq!(rig.data(valve)["size"], "DN50");
    let message = &rig.state.message;
    assert!(message.contains("Plug is not running"), "{message}");
}

#[test]
fn a_tag_that_is_taken_is_refused_and_a_copied_valve_gets_a_number() {
    let Some(mut rig) = pid_rig("prop2") else {
        return;
    };
    let first = rig.place_valve(0.0, "DN50");
    rig.select_only(&[first]);
    rig.run("COPY", crate::modify::copy_objects, &["0,0", "20,0"]);
    let second = rig.state.session().document().objects()[1].id;
    assert_eq!(rig.texts(second), ["V-2", "DN50"], "{:?}", rig.said());
    assert_eq!(rig.data(second)["tag"], "V-2");

    rig.select_only(&[second]);
    rig.set_field(&edit("plug:valve", "tag", "V-1"));
    assert_eq!(rig.data(second)["tag"], "V-2", "{:?}", rig.said());
    assert_eq!(rig.texts(second)[0], "V-2");
    assert!(rig.has_said("V-1 is already the tag of another valve."));

    // The text edited in the drawing goes into the data.
    let doc = rig.state.session().document();
    let Some(Entity::Insert(insert)) = doc.get(second).cloned() else {
        panic!("an insert")
    };
    let mut insert = insert;
    insert.attributes[0].value = loricad_core::block::typed_value("V-9", false);
    let changed = vec![(second, Entity::Insert(insert))];
    rig.state.perform(ModifyEntities::new("Edit", changed));
    rig.settle_reviews();
    assert_eq!(rig.data(second)["tag"], "V-9", "{:?}", rig.said());
}

#[test]
fn stage_6_an_older_plugin_leaves_what_a_newer_one_wrote_alone() {
    let Some(mut rig) = pid_rig("prop3") else {
        return;
    };
    let (line, arrow) = rig.draw_line();
    let newer = ExtEntry {
        data_version: 2,
        ..rig.entry(line).clone()
    };
    rig.state
        .perform(SetExt::new(line, "plug", Some(newer.clone())));
    rig.settle_reviews();

    rig.select_only(&[line]);
    rig.set_field(&edit("plug:line", "service", "Water"));
    assert_eq!(*rig.entry(line), newer);

    let stretch = crate::cmd::stretch::stretch_objects;
    rig.run("STRETCH", stretch, &["35,-5", "45,5", "40,0", "80,0"]);
    assert_eq!(points_of(&rig, line)[1], Point::new(80.0, 0.0));
    assert_in_the_middle(&rig, arrow, 0.0, 40.0);
    assert_eq!(*rig.entry(line), newer);
    assert!(rig.marked(line), "left for the newer version");
    rig.type_command("PIDCHECK");
    rig.answer(&[]);
    assert_eq!(*rig.entry(line), newer);
    assert!(rig.marked(line));
    assert_eq!(tag_of(&rig, line), "L-1");
}

const RULES: &str = r#"
import loricad

@loricad.command("TRY", "Try")
def attempt(cmd):
    here = [f.target for f in cmd.find(type="pipe")]
    if here:
        cmd.say("%s %s" % (cmd.is_read_only(here[0]), cmd.find()[0].data_version))
        cmd.set_data(here[0], 1)
    else:
        cmd.set_data(cmd.add_line((0, 0), (9, 0)), {}, type="pipe")

@loricad.command("WRONG", "Wrong")
def wrong(cmd):
    cmd.set_data(cmd.add_circle((0, 0), 1), {}, type="pipe")

loricad.run()
"#;

#[test]
fn a_type_goes_on_its_carriers_in_its_version_and_newer_data_cannot_be_set() {
    let manifest = "[permissions]\nwrite = true\n[[object]]\ntype = \"pipe\"\nname = \"Pipe\"\n\
                    carriers = [\"line\"]\ndata_version = 3\n";
    let Some(mut rig) = rig("prop4", manifest, RULES) else {
        return;
    };
    rig.type_command("WRONG");
    rig.answer(&[]);
    assert!(rig.entities().is_empty(), "nothing of the command was kept");
    assert!(rig.has_said("goes on line"), "{:?}", rig.said());
    rig.type_command("TRY");
    rig.answer(&[]);
    assert!(!rig.entities().is_empty(), "{:?}", rig.said());
    let id = rig.state.session().document().objects()[0].id;
    assert_eq!(rig.entry(id).data_version, 3);
    let newer = ExtEntry {
        data_version: 4,
        ..rig.entry(id).clone()
    };
    rig.state
        .perform(SetExt::new(id, "plug", Some(newer.clone())));
    rig.settle_reviews();
    rig.type_command("TRY");
    rig.answer(&[]);
    assert!(rig.has_said("True 4"), "{:?}", rig.said());
    assert!(rig.has_said("can only read it"), "{:?}", rig.said());
    assert_eq!(*rig.entry(id), newer);
}
