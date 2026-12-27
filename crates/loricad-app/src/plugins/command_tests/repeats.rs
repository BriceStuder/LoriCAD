//! Enter runs the last command again when it is a plugin's.

use super::*;

const ASK: &str = r#"
import loricad

@loricad.command("ONIT", "On it")
def on_it(cmd):
    cmd.say("on an object" if cmd.picked else "on nothing")
    a = cmd.get_point("Centre")
    cmd.add_circle(a, 2)

loricad.run()
"#;

impl Rig {
    /// Enter on an empty command line, as the app routes it.
    fn enter(&mut self) {
        let id = self.state.cmd_submit("").expect("a command to repeat");
        let name = id.strip_prefix(crate::plugins::ribbon::PREFIX);
        self.state.run_plugin_command(name.expect("a plugin's"));
    }

    fn count(&self, line: &str) -> usize {
        self.state.cmdline.log.iter().filter(|l| *l == line).count()
    }
}

#[test]
fn enter_places_a_series_with_a_plugins_command() {
    let Some(mut rig) = rig("series", "[permissions]\nwrite = true\n", DRAW_IT) else {
        return;
    };
    rig.type_command("DRAWIT");
    for n in 1..=3 {
        let asked = rig.answer_points(&[Point::new(0.0, 0.0), Point::new(10.0, 0.0)]);
        assert_eq!(asked, ["First point", "Second point"]);
        assert_eq!(rig.entities().len(), 2 * n);
        rig.enter();
    }
    rig.state.cancel_command();
}

#[test]
fn a_command_started_on_an_object_is_repeated_without_it() {
    let Some(mut rig) = rig("onit", "[permissions]\nwrite = true\n", ASK) else {
        return;
    };
    rig.type_command("ONIT");
    rig.answer_points(&[Point::new(0.0, 0.0)]);
    let id = rig.state.session().document().objects()[0].id;
    rig.select_only(&[id]);
    let picked = rig.state.one_selected();
    let command = rig.state.automation.plugin_hub.find("ONIT").unwrap();
    // As a double-click and the right-click menu do.
    rig.state.start_plugin_command_on(command, picked);
    rig.answer_points(&[Point::new(5.0, 0.0)]);
    assert_eq!(
        (rig.count("on nothing"), rig.count("on an object")),
        (1, 1),
        "{:?}",
        rig.state.cmdline.log
    );
    rig.enter();
    rig.answer_points(&[Point::new(9.0, 0.0)]);
    assert_eq!((rig.count("on nothing"), rig.count("on an object")), (2, 1));
    assert_eq!(rig.entities().len(), 3);
}
