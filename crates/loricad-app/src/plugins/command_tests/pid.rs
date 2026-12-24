//! The bundled P&ID reference plugin, run for real. Each stage of "Plugin
//! objects" (docs/ROADMAP.md) adds its exit test here.

use loricad_core::EntityId;

use super::*;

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
    assert_eq!(doc.objects().len(), 1);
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
enum Pick {
    At(Point),
    On(EntityId),
}

impl Rig {
    /// Answer each prompt with the next of `answers`, until the command ends.
    /// Returns the prompts it was asked.
    fn answer(&mut self, answers: &[Pick]) -> Vec<String> {
        let mut asked = Vec::new();
        let limit = Instant::now() + Duration::from_secs(30);
        while self.state.command_running() {
            assert!(Instant::now() < limit, "the command did not end");
            self.state.pump_command();
            if let Some(ask) = self.state.waiting() {
                asked.push(ask.message.clone());
                match answers.get(asked.len() - 1) {
                    Some(Pick::At(at)) => self.state.answer_point(*at),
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

    fn said(&self) -> Vec<String> {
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
    let (circle, plain) = (ids[1], ids[2]);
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
