//! Plugins asked about edits to their objects: every way a review can go.

use loricad_commands::ModifyEntities;
use loricad_core::EntityId;

use super::*;

const WATCHER: &str = r#"
import os, time
import loricad

@loricad.command("DRAW", "Draw")
def draw(cmd):
    for y in (0, 10):
        cmd.set_data(cmd.add_line((0, y), (4, y)), {"y": y}, type="pipe")

@loricad.review
def review(edit):
    for what in ("changed", "copied", "replaced", "erased"):
        for one in getattr(edit, what):
            edit.say("%s: %s %s of %s" % (edit.command, what, one.value, one.source))
    mode = MODE
    if mode == "refuse":
        edit.refuse("Leave it alone.")
    if mode == "raise":
        raise ValueError("oh dear")
    if mode == "hang":
        time.sleep(60)
    if mode == "exit":
        os._exit(3)
    if mode == "ask":
        edit._connection.call("plugin.prompt", {"call_id": edit._id, "kind": "point", "message": "Where"})
    if mode == "follow":
        now = edit.entities([one.entity_id for one in edit.changed])
        for one in edit.changed:
            end = now[one.entity_id]["geometry"]["end"]
            edit.add_circle((end["x"], end["y"]), 1)

@loricad.on("objects.undone")
def undone(event):
    loricad.set_status("undone", str(len(event.data["ids"])))

loricad.run()
"#;

const WRITE: &str = "[permissions]\nwrite = true\n";

/// Two lines of a plugin that answers reviews as `mode` says.
fn watched(name: &str, mode: &str) -> Option<(Rig, [EntityId; 2])> {
    let script = WATCHER.replace("MODE\n", &format!("{mode:?}\n"));
    let mut rig = rig(name, WRITE, &script)?;
    rig.type_command("DRAW");
    rig.settle();
    rig.ready();
    let ids: Vec<EntityId> = (rig.state.session().document().objects().iter())
        .map(|o| o.id)
        .collect();
    let [a, b] = ids[..] else {
        panic!("two lines: {:?}", rig.state.cmdline.log)
    };
    Some((rig, [a, b]))
}

fn line_to(x: f64) -> Entity {
    Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(x, 0.0),
    }
}

impl Rig {
    fn heard(&self, text: &str) -> bool {
        self.state.cmdline.shown_log().any(|l| l.contains(text))
    }

    /// Start moving the first line right by 5, without waiting for the end.
    fn begin_move(&mut self, id: EntityId) {
        self.select_only(&[id]);
        self.state
            .start_command("MOVE", crate::modify::move_objects);
        self.settle();
        self.state.cmd_submit("0,0");
        self.settle();
        self.state.cmd_submit("5,0");
    }

    fn at(&self, id: EntityId) -> f64 {
        match self.state.session().document().get(id) {
            Some(Entity::Line { start, .. }) => start.x,
            other => panic!("a line: {other:?}"),
        }
    }

    fn unreviewed(&self, id: EntityId) -> bool {
        self.state.session().document().is_unreviewed(id, "plug")
    }
}

#[test]
fn what_follows_an_edit_is_part_of_its_undo_step() {
    let Some((mut rig, [a, _])) = watched("rev_follow", "follow") else {
        return;
    };
    assert!(!rig.heard("changed"), "its own edit is not reviewed");
    rig.begin_move(a);
    rig.settle();
    assert!(
        rig.heard("Move: changed {'y': 0} of None"),
        "{:?}",
        rig.said()
    );
    let circle = Entity::Circle {
        center: Point::new(9.0, 0.0),
        radius: 1.0,
    };
    assert_eq!(rig.entities().last(), Some(&circle));
    assert!(!rig.unreviewed(a));
    assert_eq!(rig.state.undo().as_deref(), Some("Move"));
    assert_eq!((rig.entities().len(), rig.at(a)), (2, 0.0));
    // Undo is not reviewed, but the plugin hears of it.
    let hub = Arc::clone(&rig.state.automation.plugin_hub);
    until("the plugin to hear of the undo", || {
        rig.tick();
        hub.status_items().iter().any(|i| i.text == "1")
    });
    rig.state.redo();
    rig.settle_reviews();
    assert_eq!(rig.entities().len(), 3);
}

#[test]
fn an_edit_made_without_a_command_is_reviewed_in_the_background() {
    let Some((mut rig, [a, _])) = watched("rev_back", "follow") else {
        return;
    };
    let change = vec![(a, line_to(7.0))];
    rig.state.perform(ModifyEntities::new("Edit", change));
    rig.tick();
    assert!(rig.unreviewed(a), "marked while it is not known to be fine");
    rig.settle_reviews();
    assert!(!rig.unreviewed(a));
    assert_eq!(rig.entities().len(), 3);
    rig.state.undo();
    assert_eq!(rig.entities().len(), 2);
}

#[test]
fn a_refused_edit_is_taken_back_and_the_user_told_why() {
    let Some((mut rig, [a, _])) = watched("rev_refuse", "refuse") else {
        return;
    };
    rig.begin_move(a);
    rig.settle();
    assert!(!rig.state.command_running());
    assert!(rig.heard("Plug: Leave it alone."), "{:?}", rig.said());
    assert_eq!(rig.at(a), 0.0);
    assert!(!rig.unreviewed(a));
    assert!(!rig.state.session().history().can_redo());
    let change = vec![(a, line_to(7.0))];
    rig.state.perform(ModifyEntities::new("Edit", change));
    rig.settle_reviews();
    assert_eq!(rig.entities()[0], line_to(4.0));
}

#[test]
fn a_plugin_that_fails_stops_or_asks_leaves_the_edit_standing_and_marked() {
    for (mode, told) in [
        ("raise", "Plug: oh dear"),
        ("exit", "Plug stopped before it had checked the edit."),
        ("ask", "A review cannot ask the user anything"),
    ] {
        let Some((mut rig, [a, b])) = watched(&format!("rev_{mode}"), mode) else {
            return;
        };
        rig.begin_move(a);
        rig.settle();
        assert!(rig.heard(told), "{mode}: {:?}", rig.said());
        assert_eq!(rig.at(a), 5.0, "{mode}");
        assert!(rig.unreviewed(a) && !rig.unreviewed(b), "{mode}");
    }
}

#[test]
fn esc_ends_the_wait_for_a_plugin_that_hangs_and_takes_the_edit_back() {
    let Some((mut rig, [a, _])) = watched("rev_hang", "hang") else {
        return;
    };
    rig.begin_move(a);
    let mut longest = Duration::ZERO;
    until("the user to be told", || {
        let begun = Instant::now();
        rig.state.pump_command();
        longest = longest.max(begun.elapsed());
        rig.heard("Waiting for Plug to check the edit. Press Esc to cancel it.")
    });
    assert!(rig.state.command_running(), "no time limit");
    assert_eq!(rig.at(a), 5.0, "the native edit shows meanwhile");
    assert!(longest < Duration::from_secs(1), "a frame took {longest:?}");
    rig.state.cancel_command();
    assert!(!rig.state.command_running());
    assert_eq!(rig.at(a), 0.0);
    assert!(!rig.unreviewed(a));
    // Undo during the wait takes back that edit and no other.
    rig.begin_move(a);
    until("the edit to be made", || {
        rig.state.pump_command();
        rig.at(a) == 5.0
    });
    assert_eq!(rig.state.undo().as_deref(), Some("Move"));
    assert_eq!((rig.at(a), rig.entities().len()), (0.0, 2));
}

#[test]
fn an_edit_on_top_overtakes_a_review_and_leaves_the_mark() {
    let Some((mut rig, [a, _])) = watched("rev_late", "hang") else {
        return;
    };
    let change = vec![(a, line_to(7.0))];
    rig.state.perform(ModifyEntities::new("Edit", change));
    rig.tick();
    assert_eq!(rig.state.automation.plugin_reviews.len(), 1);
    rig.state.add_entity(line_to(1.0));
    rig.settle_reviews();
    assert!(rig.unreviewed(a));
    assert_eq!(rig.entities()[0], line_to(7.0), "the edit stands");
}

#[test]
fn an_edit_while_the_plugin_is_off_is_marked_and_one_that_wants_no_reviews_is_not_asked() {
    let Some((mut rig, [a, b])) = watched("rev_off", "") else {
        return;
    };
    rig.state
        .automation
        .plugin_hub
        .port("plug")
        .unwrap()
        .set_reviewing(false);
    rig.begin_move(a);
    rig.settle();
    assert!(!rig.heard("changed") && !rig.unreviewed(a));
    rig.runner.stop("plug");
    rig.begin_move(b);
    rig.settle();
    assert!(rig.unreviewed(b) && !rig.unreviewed(a));
}
