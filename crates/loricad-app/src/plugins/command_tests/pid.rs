//! The bundled P&ID reference plugin, run for real. Each stage of "Plugin
//! objects" (docs/ROADMAP.md) adds its exit test here.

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
    let data: serde_json::Value =
        serde_json::from_str(doc.ext_get(line.id, "plug").expect("tagged")).unwrap();
    assert_eq!(data["kind"], "process_line");
    rig.state.undo();
    let doc = rig.state.session().document();
    assert!(doc.objects().is_empty() && !doc.has_ext(), "one undo step");
}
