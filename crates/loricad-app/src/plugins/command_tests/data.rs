//! A plugin's own data beyond one object: the type kept beside it, `find`,
//! drawing-level data and the object prompt's refusals.

use super::*;

/// Run `name` to its end, answering any point prompt with the origin.
fn run(rig: &mut Rig, name: &str) {
    rig.type_command(name);
    rig.answer_points(&[Point::new(0.0, 0.0)]);
}

fn said(rig: &Rig) -> Vec<String> {
    rig.state.cmdline.shown_log().collect()
}

fn heard(rig: &Rig, text: &str) -> bool {
    said(rig).iter().any(|l| l.contains(text))
}

#[test]
fn find_sees_this_commands_changes_and_pages_through_a_large_drawing() {
    let script = r#"
import loricad

@loricad.command("MANY", "Many")
def many(cmd):
    refs = cmd.add(*[{"geometry": {"type": "circle", "center": {"x": i, "y": 0}, "radius": 0.25}} for i in range(1005)])
    # Tagged last to first, so the tagging order is neither the order added
    # nor the order of the names (r10 before r2).
    for i, ref in reversed(list(enumerate(refs))):
        cmd.set_data(ref, {"n": i}, type="dot" if i % 2 else "odd")
    cmd.delete(refs[3])
    found = cmd.find(type="dot")
    tagged = [r for i, r in reversed(list(enumerate(refs))) if i % 2 and i != 3]
    in_order = [f.target for f in found] == tagged
    cmd.say("held %d %s in order %s" % (len(found), type(found[0].target).__name__, in_order))

@loricad.command("COUNT", "Count")
def count(cmd):
    dots = cmd.find(type="dot")
    every = cmd.find()
    first = dots[0].target
    cmd.set_data(first, {"n": -1})
    cmd.delete(dots[1].target)
    after = cmd.find(type="dot")
    cmd.say("dots %d all %d after %d kept %s %s" % (
        len(dots), len(every), len(after), cmd.get_type(first), cmd.get_data(first)["n"]))

loricad.run()
"#;
    let Some(mut rig) = rig("find", "[permissions]\nwrite = true\n", script) else {
        return;
    };
    run(&mut rig, "MANY");
    // 502 odd numbers below 1005, less the one deleted (3); seen as Refs.
    assert!(
        heard(&rig, "held 501 Ref in order True"),
        "{:?}",
        said(&rig)
    );
    run(&mut rig, "COUNT");
    // Over one page (1,000), by id now; a set without a type keeps it.
    assert!(
        heard(&rig, "dots 501 all 1004 after 500 kept dot -1"),
        "{:?}",
        said(&rig)
    );
}

#[test]
fn drawing_data_is_seen_in_the_command_kept_with_it_and_undone_with_it() {
    let script = r#"
import loricad

@loricad.command("BUMP", "Bump")
def bump(cmd):
    before = cmd.drawing_data()
    cmd.set_drawing_data({"n": (before or {}).get("n", 0) + 1})
    cmd.say("was %s now %s" % (before, cmd.drawing_data()))

loricad.run()
"#;
    let Some(mut rig) = rig("drawing", "[permissions]\nwrite = true\n", script) else {
        return;
    };
    run(&mut rig, "BUMP");
    run(&mut rig, "BUMP");
    assert!(heard(&rig, "was None now {'n': 1}"), "{:?}", said(&rig));
    assert!(heard(&rig, "was {'n': 1} now {'n': 2}"), "{:?}", said(&rig));
    let doc = rig.state.session().document();
    assert_eq!(doc.drawing_ext("plug"), Some(r#"{"n":2}"#));
    rig.state.undo();
    let doc = rig.state.session().document();
    assert_eq!(doc.drawing_ext("plug"), Some(r#"{"n":1}"#));
}

#[test]
fn a_bad_type_a_bad_kind_and_drawing_data_without_permission_are_refused() {
    let script = r#"
import loricad

@loricad.command("BAD", "Bad")
def bad(cmd):
    for name, attempt in [
        ("type", lambda: cmd.set_data(cmd.add_line((0, 0), (1, 0)), 1, type="pid:line")),
        ("kind", lambda: cmd.get_object("Pick", kinds=["pipe"])),
        ("find", lambda: cmd.find(type="a b")),
        ("drawing", lambda: cmd.set_drawing_data(1)),
    ]:
        try:
            attempt()
            cmd.say("%s allowed" % name)
        except loricad.LoriCADError as e:
            cmd.say("%s refused: %s" % (name, e.code))

loricad.run()
"#;
    // Without write permission the add and the drawing data are refused.
    let Some(mut rig) = rig("refused", "", script) else {
        return;
    };
    run(&mut rig, "BAD");
    for line in [
        "type refused: scope_denied",
        "kind refused: invalid_arguments",
        "find refused: invalid_arguments",
        "drawing refused: scope_denied",
    ] {
        assert!(heard(&rig, line), "{line}: {:?}", said(&rig));
    }
    assert!(!rig.state.session().document().has_ext());
}

const PICK: &str = r#"
import loricad

@loricad.command("PICK", "Pick")
def pick(cmd):
    cmd.add_line((0, 0), (1, 0))
    picked = cmd.get_object("Select an object")
    cmd.say("picked %r" % (picked,))

loricad.run()
"#;

fn at_the_object_prompt(rig: &mut Rig) {
    rig.type_command("PICK");
    until("the object prompt", || {
        rig.state.pump_command();
        rig.state
            .waiting()
            .is_some_and(|a| a.message == "Select an object")
    });
}

#[test]
fn enter_at_the_object_prompt_answers_none_and_the_command_goes_on() {
    let Some(mut rig) = rig("enter", "[permissions]\nwrite = true\n", PICK) else {
        return;
    };
    at_the_object_prompt(&mut rig);
    rig.state.answer_enter();
    until("the command to end", || {
        rig.state.pump_command();
        !rig.state.command_running()
    });
    assert!(heard(&rig, "picked None"), "{:?}", said(&rig));
    assert_eq!(rig.entities().len(), 1, "what it drew before is kept");
}

#[test]
fn esc_at_the_object_prompt_cancels_the_command_and_keeps_nothing() {
    let Some(mut rig) = rig("esc", "[permissions]\nwrite = true\n", PICK) else {
        return;
    };
    at_the_object_prompt(&mut rig);
    rig.state.cancel_command();
    assert!(!rig.state.command_running());
    assert!(rig.entities().is_empty());
    assert!(!heard(&rig, "picked"), "{:?}", said(&rig));
    // The plugin gave up that run and answers the next.
    at_the_object_prompt(&mut rig);
    rig.state.answer_enter();
    until("the command to end", || {
        rig.state.pump_command();
        !rig.state.command_running()
    });
    assert!(heard(&rig, "picked None"), "{:?}", said(&rig));
}

#[test]
fn references_are_seen_in_the_command_kept_with_the_data_and_checked() {
    let script = r#"
import loricad

def refused(cmd, what, target, value, refs):
    try:
        cmd.set_data(target, value, refs=refs)
        cmd.say("%s allowed" % what)
    except loricad.LoriCADError as e:
        cmd.say("%s refused: %s" % (what, e.code))

@loricad.command("LINK", "Link")
def link(cmd):
    a, b, c = [cmd.add_circle((i, 0), 0.25) for i in range(3)]
    cmd.set_data(a, {"n": 1}, type="hub", refs={"to": [b, c], "none": []})
    cmd.set_data(b, {}, refs={"hub": [a]})
    cmd.set_data(a, {"n": 2})
    cmd.say("held %s" % (cmd.get_refs(a) == {"to": [b, c]}))
    cmd.delete(c)
    cmd.say("found %s" % (cmd.find(type="hub")[0].refs == {"to": [b]}))
    refused(cmd, "deleted", b, {}, {"to": [c]})
    refused(cmd, "missing", b, {}, {"to": ["999"]})
    refused(cmd, "name", b, {}, {"two words": [a]})
    refused(cmd, "no value", b, None, {"to": [a]})

@loricad.command("RELINK", "Relink")
def relink(cmd):
    hub = cmd.find(type="hub")[0]
    [b] = hub.refs["to"]
    cmd.say("ids %s %s" % (cmd.get_refs(b) == {"hub": [hub.target]}, hub.value["n"]))
    cmd.set_data(b, {}, refs={})
    cmd.say("cleared %s" % cmd.get_refs(b))

loricad.run()
"#;
    let Some(mut rig) = rig("refs", "[permissions]\nwrite = true\n", script) else {
        return;
    };
    run(&mut rig, "LINK");
    run(&mut rig, "RELINK");
    for line in [
        "held True",
        "found True",
        "deleted refused: invalid_reference",
        "missing refused: invalid_reference",
        "name refused: invalid_arguments",
        "no value refused: invalid_arguments",
        "ids True 2",
        "cleared {}",
    ] {
        assert!(heard(&rig, line), "{line}: {:?}", said(&rig));
    }
    let refs = |rig: &Rig| {
        let doc = rig.state.session().document();
        let ids: Vec<_> = doc.objects().iter().map(|o| o.id).collect();
        let of = |id| doc.ext_entry(id, "plug").unwrap().refs.clone();
        (ids.clone(), of(ids[0]), of(ids[1]))
    };
    let (ids, hub, spoke) = refs(&rig);
    assert_eq!(hub["to"], [ids[1]]);
    assert!(spoke.is_empty());
    rig.state.undo();
    assert_eq!(refs(&rig).2["hub"], [ids[0]], "one undo brings it back");
}
