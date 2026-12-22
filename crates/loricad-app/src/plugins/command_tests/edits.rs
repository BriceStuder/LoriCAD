//! A plugin command that changes objects as well as adding them, and tags
//! what it adds in the same command (`plugin.edit`, references).

use super::*;

/// Run `name` to its end, answering any point prompt with the origin.
fn run(rig: &mut Rig, name: &str) {
    rig.type_command(name);
    rig.answer_points(&[Point::new(0.0, 0.0)]);
}

fn said(rig: &Rig) -> Vec<String> {
    rig.state.cmdline.shown_log().collect()
}

#[test]
fn a_command_draws_an_object_and_tags_it_in_one_undo_step() {
    let script = r#"
import loricad

@loricad.command("TAGLINE", "Tag line")
def tag_line(cmd):
    line = cmd.add_line((0, 0), (10, 0))
    cmd.set_data(line, {"line_number": "L-100"})
    cmd.say("seen %s" % cmd.get_data(line)["line_number"])

loricad.run()
"#;
    let Some(mut rig) = rig("tagline", "[permissions]\nwrite = true\n", script) else {
        return;
    };
    run(&mut rig, "TAGLINE");
    assert!(
        said(&rig).iter().any(|l| l.contains("seen L-100")),
        "{:?}",
        said(&rig)
    );
    let doc = rig.state.session().document();
    let line = doc.objects()[0].id;
    assert_eq!(
        doc.ext_get(line, "plug"),
        Some(r#"{"line_number":"L-100"}"#)
    );
    rig.state.undo();
    let doc = rig.state.session().document();
    assert!(
        doc.objects().is_empty(),
        "the line and its data went in one step"
    );
    assert!(!doc.has_ext());
}

#[test]
fn a_command_patches_and_deletes_existing_objects() {
    let mut rig_state = AppState::new();
    let ids: Vec<u64> = (0..2)
        .map(|i| {
            rig_state.perform(loricad_commands::AddEntity::new(Entity::Line {
                start: Point::new(0.0, f64::from(i)),
                end: Point::new(1.0, f64::from(i)),
            }));
            rig_state.session().document().objects()[i as usize].id.0
        })
        .collect();
    let script = format!(
        r#"
import loricad

@loricad.command("CHANGEIT", "Change it")
def change_it(cmd):
    cmd.patch({a}, {{"type": "line", "end": (5, 0)}})
    cmd.delete({b})

loricad.run()
"#,
        a = ids[0],
        b = ids[1]
    );
    let Some(mut rig) = rig("changeit", "[permissions]\nwrite = true\n", &script) else {
        return;
    };
    for i in 0..2 {
        rig.state
            .perform(loricad_commands::AddEntity::new(Entity::Line {
                start: Point::new(0.0, f64::from(i)),
                end: Point::new(1.0, f64::from(i)),
            }));
    }
    run(&mut rig, "CHANGEIT");
    let drawn = rig.entities();
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    assert!(matches!(&drawn[0], Entity::Line { end, .. } if (end.x - 5.0).abs() < 1e-9));
    rig.state.undo();
    assert_eq!(
        rig.entities().len(),
        2,
        "the patch and the delete were one step"
    );
}

#[test]
fn a_refused_step_changes_nothing_held_and_the_command_goes_on() {
    let script = r#"
import loricad

@loricad.command("CAREFUL", "Careful")
def careful(cmd):
    kept = cmd.add_circle((0, 0), 1)
    gone = cmd.add_circle((5, 0), 1)
    cmd.delete(gone)
    try:
        cmd.set_data(gone, {"x": 1})
    except loricad.LoriCADError as error:
        cmd.say("refused: %s" % error)
    try:
        cmd.get_data(loricad.Ref("never"))
    except loricad.LoriCADError as error:
        cmd.say("unknown: %s" % error)
    cmd.set_data(kept, {"x": 2})

loricad.run()
"#;
    let Some(mut rig) = rig("careful", "[permissions]\nwrite = true\n", script) else {
        return;
    };
    run(&mut rig, "CAREFUL");
    let log = said(&rig);
    assert!(log.iter().any(|l| l.starts_with("refused:")), "{log:?}");
    assert!(log.iter().any(|l| l.starts_with("unknown:")), "{log:?}");
    let doc = rig.state.session().document();
    assert_eq!(doc.objects().len(), 1, "the deleted circle never appears");
    let kept = doc.objects()[0].id;
    assert_eq!(doc.ext_get(kept, "plug"), Some(r#"{"x":2}"#));
}

#[test]
fn an_object_tagged_and_then_deleted_keeps_nothing() {
    let script = r#"
import loricad

@loricad.command("TAGDROP", "Tag and drop")
def tag_drop(cmd):
    line = cmd.add_line((0, 0), (1, 0))
    cmd.set_data(line, 1)
    cmd.delete(line)
    cmd.add_line((0, 1), (1, 1))

loricad.run()
"#;
    let Some(mut rig) = rig("tagdrop", "[permissions]\nwrite = true\n", script) else {
        return;
    };
    run(&mut rig, "TAGDROP");
    let doc = rig.state.session().document();
    assert_eq!(doc.objects().len(), 1);
    assert!(!doc.has_ext());
}
