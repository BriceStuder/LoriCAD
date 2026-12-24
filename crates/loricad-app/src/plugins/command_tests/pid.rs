//! The bundled P&ID reference plugin, run for real. Each stage of "Plugin
//! objects" (docs/ROADMAP.md) adds its exit test here.

use loricad_core::EntityId;

use super::*;

/// The plugin's folder.
fn pid_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/pid")
}

/// The plugin's folder, checked as a package, and its entry script.
fn pid_script() -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    let found = super::super::discover(Some(&folder), None);
    let pid = found.iter().find(|p| p.id == "pid").unwrap();
    assert_eq!(pid.problem(), None);
    let manifest = pid.manifest.as_ref().unwrap();
    assert!(manifest.permissions.write && !manifest.permissions.read);
    std::fs::read_to_string(pid.dir.join(&manifest.entry)).unwrap()
}

#[test]
fn stage_1_pidline_draws_a_line_and_tags_it_in_one_command() {
    let Some(mut rig) = rig("pid1", "[permissions]\nwrite = true\n", &pid_script()) else {
        return;
    };
    rig.type_command("PIDLINE");
    let asked = rig.answer_points(&[Point::new(0.0, 0.0), Point::new(20.0, 0.0)]);
    assert_eq!(asked, ["Specify start point", "Specify end point"]);
    let doc = rig.state.session().document();
    assert_eq!(doc.objects().len(), 2, "the line and its flow arrow");
    let line = &doc.objects()[0];
    assert!(matches!(&line.entity, Entity::Polyline { points, .. } if points.len() == 2));
    let entry = doc.ext_entry(line.id, "plug").expect("tagged");
    assert_eq!(entry.object_type.as_deref(), Some("line"));
    let data: serde_json::Value = serde_json::from_str(&entry.data).unwrap();
    assert_eq!(data["tag"], "L-1");
    rig.state.undo();
    let doc = rig.state.session().document();
    assert!(doc.objects().is_empty() && !doc.has_ext(), "one undo step");
    assert_eq!(doc.drawing_ext("plug"), None, "the counter is undone too");
}

/// An answer to one prompt: a point, or a click on an object.
pub(super) enum Pick {
    At(Point),
    On(EntityId),
    Word(&'static str),
}

impl Rig {
    /// Answer each prompt with the next of `answers`, until the command ends.
    /// Returns the prompts it was asked.
    pub(super) fn answer(&mut self, answers: &[Pick]) -> Vec<String> {
        let mut asked = Vec::new();
        let limit = Instant::now() + Duration::from_secs(30);
        while self.state.command_running() {
            assert!(Instant::now() < limit, "the command did not end");
            self.tick();
            if let Some(ask) = self.state.waiting() {
                asked.push(ask.message.clone());
                match answers.get(asked.len() - 1) {
                    Some(Pick::At(at)) => self.state.answer_point(*at),
                    Some(Pick::Word(word)) => self.state.answer_keyword(word),
                    Some(Pick::On(id)) => {
                        self.state
                            .answer_object(Point::new(0.0, 0.0), Some(*id), false)
                    }
                    None => panic!("asked more than expected: {asked:?}"),
                }
            } else {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        asked
    }

    pub(super) fn said(&self) -> Vec<String> {
        self.state.cmdline.shown_log().collect()
    }
}

#[test]
fn stage_2_pidtag_asks_for_a_line_numbers_it_from_the_drawing_and_finds_every_line() {
    let Some(mut rig) = rig("pid2", "[permissions]\nwrite = true\n", &pid_script()) else {
        return;
    };
    rig.type_command("PIDLINE");
    rig.answer(&[
        Pick::At(Point::new(0.0, 0.0)),
        Pick::At(Point::new(10.0, 0.0)),
    ]);
    rig.state.add_entity(Entity::Circle {
        center: Point::new(50.0, 0.0),
        radius: 2.0,
    });
    rig.state.add_entity(Entity::Line {
        start: Point::new(0.0, 5.0),
        end: Point::new(10.0, 5.0),
    });
    let ids: Vec<EntityId> = rig
        .state
        .session()
        .document()
        .objects()
        .iter()
        .map(|o| o.id)
        .collect();
    let (circle, plain) = (ids[2], ids[3]);
    rig.type_command("PIDTAG");
    // A circle is not a kind PIDTAG takes: it says so and asks again.
    let asked = rig.answer(&[Pick::On(circle), Pick::On(plain)]);
    assert_eq!(
        asked,
        ["Select a line or polyline", "Select a line or polyline"]
    );
    let log = rig.said();
    assert!(
        log.iter().any(|l| l.contains("cannot be selected here")),
        "{log:?}"
    );
    assert!(
        log.iter()
            .any(|l| l.contains("Tagged L-2; the drawing has 2 P&ID lines.")),
        "{log:?}"
    );
    let doc = rig.state.session().document();
    assert_eq!(
        doc.ext_entry(plain, "plug").unwrap().object_type.as_deref(),
        Some("line")
    );
    assert_eq!(doc.ext_get(circle, "plug"), None);
    let counter: serde_json::Value =
        serde_json::from_str(doc.drawing_ext("plug").unwrap()).unwrap();
    assert_eq!(counter["next_line"], 3);
    rig.type_command("PIDLIST");
    rig.answer(&[]);
    let log = rig.said();
    assert!(
        log.iter().any(|l| l.contains("2 P&ID lines: L-1, L-2")),
        "{log:?}"
    );
}

/// A rig running `pid` with its own blocks, as its manifest names them.
pub(super) fn pid_rig(name: &str) -> Option<Rig> {
    // The manifest from there on: permissions, blocks and declared objects.
    let manifest = std::fs::read_to_string(pid_dir().join("plugin.toml")).unwrap();
    let from = manifest.find("[permissions]").unwrap();
    let rig = rig(name, &manifest[from..], &pid_script())?;
    let blocks = rig.root.join("plug/blocks");
    std::fs::create_dir_all(&blocks).unwrap();
    let valve = "PID_VALVE.lcblock";
    std::fs::copy(pid_dir().join("blocks").join(valve), blocks.join(valve)).unwrap();
    Some(rig)
}

/// The values of an insert's attributes, by tag.
pub(super) fn values_of(entity: &Entity) -> Vec<(String, String)> {
    let Entity::Insert(insert) = entity else {
        panic!("an insert: {entity:?}")
    };
    insert
        .attributes
        .iter()
        .map(|a| (a.tag.clone(), a.value.display()))
        .collect()
}

#[test]
fn stage_3_pidvalve_places_a_valve_with_attributes_from_its_own_block() {
    let Some(mut rig) = pid_rig("pid3") else {
        return;
    };
    assert!(
        Manifest::parse(&std::fs::read_to_string(pid_dir().join("plugin.toml")).unwrap())
            .is_ok_and(|m| m.content.blocks == "blocks/")
    );
    for (at, size) in [(0.0, "DN80"), (20.0, "DN50")] {
        rig.type_command("PIDVALVE");
        let asked = rig.answer(&[Pick::At(Point::new(at, 0.0)), Pick::Word(size)]);
        assert_eq!(asked, ["Specify insertion point", "Enter valve size"]);
    }
    let doc = rig.state.session().document();
    let valves: Vec<_> = doc.objects().iter().collect();
    assert_eq!(valves.len(), 2);
    assert_eq!(
        values_of(&valves[0].entity),
        [("TAG".into(), "V-1".into()), ("SIZE".into(), "DN80".into())]
    );
    assert_eq!(values_of(&valves[1].entity)[0].1, "V-2");
    let entry = doc.ext_entry(valves[1].id, "plug").unwrap();
    assert_eq!(entry.object_type.as_deref(), Some("valve"));
    let named = doc
        .blocks()
        .iter()
        .filter(|b| b.name == "PID_VALVE")
        .count();
    assert_eq!(named, 1, "the block came in once, with the first valve");
    // The block came in with the first valve's undo step.
    rig.state.undo();
    assert!(rig
        .state
        .session()
        .document()
        .block_named("PID_VALVE")
        .is_some());
    rig.state.undo();
    let doc = rig.state.session().document();
    assert!(doc.objects().is_empty());
    assert!(doc.block_named("PID_VALVE").is_none());
}

/// What `id` refers to, by the names the plugin gave.
fn refs_of(doc: &loricad_core::Document, id: EntityId) -> loricad_core::ExtRefs {
    doc.ext_entry(id, "plug").expect("tagged").refs.clone()
}

/// The last two objects are a line and its arrow, linked to each other.
pub(super) fn last_pair(rig: &Rig) -> (EntityId, EntityId) {
    let doc = rig.state.session().document();
    let [.., line, arrow] = doc.objects() else {
        panic!("two objects")
    };
    assert_eq!(refs_of(doc, line.id)["arrows"], [arrow.id]);
    assert_eq!(refs_of(doc, arrow.id)["line"], [line.id]);
    (line.id, arrow.id)
}

#[test]
fn stage_4_a_copied_line_and_arrow_refer_to_each_other_and_a_paste_drops_what_stayed() {
    let Some(mut rig) = pid_rig("pid4") else {
        return;
    };
    rig.type_command("PIDLINE");
    rig.answer(&[
        Pick::At(Point::new(0.0, 0.0)),
        Pick::At(Point::new(40.0, 0.0)),
    ]);
    let (line, arrow) = last_pair(&rig);

    // COPY both: the copies are a pair of their own.
    rig.select_only(&[line, arrow]);
    rig.run("COPY", crate::modify::copy_objects, &["0,0", "0,20"]);
    let (line2, arrow2) = last_pair(&rig);
    assert!(line2 != line && arrow2 != arrow);
    rig.type_command("PIDINFO");
    rig.answer(&[Pick::On(line2)]);
    assert!(rig
        .said()
        .iter()
        .any(|l| l.contains("Line L-2 with 1 flow arrow.")));

    // Erased, the arrow is not counted; undo brings it back.
    rig.state
        .perform(loricad_commands::RemoveEntities::new(vec![arrow2]));
    rig.type_command("PIDINFO");
    rig.answer(&[Pick::On(line2)]);
    assert!(rig
        .said()
        .iter()
        .any(|l| l.contains("Line L-2 with 0 flow arrows.")));
    rig.state.undo();
    last_pair(&rig);

    // The arrow alone, in another drawing: its line stayed behind.
    assert!(rig.state.copy_to_clipboard(&[arrow], None));
    rig.state.new_document();
    rig.state.paste_to_original();
    let doc = rig.state.session().document();
    let pasted = doc.objects()[0].id;
    assert!(refs_of(doc, pasted).is_empty());
    rig.type_command("PIDINFO");
    rig.answer(&[Pick::On(pasted)]);
    assert!(rig
        .said()
        .iter()
        .any(|l| l.contains("A flow arrow whose line is gone.")));
}

/// The corners of a polyline.
pub(super) fn points_of(rig: &Rig, id: EntityId) -> Vec<Point> {
    match rig.state.session().document().get(id) {
        Some(Entity::Polyline { points, .. }) => points.clone(),
        other => panic!("a polyline: {other:?}"),
    }
}

/// The arrow of `line` is in the middle of it (level, `x0` to `x1`).
pub(super) fn assert_in_the_middle(rig: &Rig, arrow: EntityId, x0: f64, x1: f64) {
    let points = points_of(rig, arrow);
    let middle = (points[0].x + points[1].x) / 2.0;
    assert!((middle - (x0 + x1) / 2.0).abs() < 1e-9, "{points:?}");
}

pub(super) fn tag_of(rig: &Rig, id: EntityId) -> String {
    let doc = rig.state.session().document();
    let data: serde_json::Value = serde_json::from_str(doc.ext_get(id, "plug").unwrap()).unwrap();
    data["tag"].as_str().unwrap().to_owned()
}

#[test]
fn stage_5_the_arrow_follows_a_stretch_copies_are_numbered_and_an_erase_takes_the_arrow() {
    let Some(mut rig) = pid_rig("pid5") else {
        return;
    };
    rig.type_command("PIDLINE");
    rig.answer(&[
        Pick::At(Point::new(0.0, 0.0)),
        Pick::At(Point::new(40.0, 0.0)),
    ]);
    let (line, arrow) = last_pair(&rig);
    let stretch = crate::cmd::stretch::stretch_objects;
    rig.run("STRETCH", stretch, &["35,-5", "45,5", "40,0", "80,0"]);
    assert_eq!(points_of(&rig, line)[1], Point::new(80.0, 0.0));
    assert_in_the_middle(&rig, arrow, 0.0, 80.0);
    rig.state.undo();
    assert_eq!(points_of(&rig, line)[1], Point::new(40.0, 0.0));
    assert_in_the_middle(&rig, arrow, 0.0, 40.0);

    // Copied without its arrow, a line gets one of its own and a number.
    rig.select_only(&[line]);
    rig.run("COPY", crate::modify::copy_objects, &["0,0", "0,20"]);
    let (copy, own) = last_pair(&rig);
    assert_eq!(
        (tag_of(&rig, line), tag_of(&rig, copy)),
        ("L-1".into(), "L-2".into())
    );
    assert!(own != arrow && points_of(&rig, own)[0].y == 20.0);
    assert_eq!(
        refs_of(rig.state.session().document(), line)["arrows"],
        [arrow]
    );

    // Erased, it takes that arrow and no other; one undo brings both back.
    rig.select_only(&[copy]);
    rig.run("ERASE", crate::erase::erase_objects, &[]);
    assert_eq!(rig.entities().len(), 2);
    rig.state.undo();
    assert_eq!(rig.entities().len(), 4);

    // With the plugin off nothing follows. PIDCHECK sees to it later.
    rig.runner.stop("plug");
    rig.select_only(&[line, arrow]);
    rig.run("COPY", crate::modify::copy_objects, &["0,0", "0,40"]);
    rig.run("STRETCH", stretch, &["35,-5", "45,5", "40,0", "80,0"]);
    let (third, _) = last_pair(&rig);
    assert_eq!(tag_of(&rig, third), "L-1");
    assert_in_the_middle(&rig, arrow, 0.0, 40.0);
    rig.restart();
    rig.type_command("PIDCHECK");
    rig.answer(&[]);
    assert!(
        rig.said()
            .iter()
            .any(|l| l.contains("Checked 2 P&ID lines.")),
        "{:?}",
        rig.said()
    );
    assert_in_the_middle(&rig, arrow, 0.0, 80.0);
    let doc = rig.state.session().document();
    let marked = doc
        .objects()
        .iter()
        .filter(|o| doc.is_unreviewed(o.id, "plug"));
    assert_eq!(marked.count(), 0);
    let mut tags: Vec<String> = [line, copy, third].map(|id| tag_of(&rig, id)).into();
    tags.sort();
    assert_eq!(tags, ["L-1", "L-2", "L-3"]);
}
