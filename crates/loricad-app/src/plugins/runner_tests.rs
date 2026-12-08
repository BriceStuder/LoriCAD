//! The runner with a real Python program on a real socket, the test thread
//! standing in for the UI thread by polling the core. Skipped when this
//! machine has no Python.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::launch::{python, Env};
use super::{Manifest, Plugin, Runner, Source, Status};
use crate::automation::{fresh_instance_id, AutomationCore};
use crate::state::AppState;

fn have_python(env: &Env) -> bool {
    std::process::Command::new(&env.python)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn env(root: &std::path::Path) -> Env {
    Env {
        python: python(None, std::env::var_os("LORICAD_PYTHON").as_deref()),
        sdk: Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../sdk/python")),
        run_dir: Some(root.join("run")),
        data_root: Some(root.join("data")),
        venv_root: Some(root.join("venvs")),
    }
}

fn new_runner() -> Runner {
    Runner::new(std::sync::Arc::default())
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lc_runner_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn plugin(root: &std::path::Path, id: &str, permissions: &str, script: &str) -> Plugin {
    let dir = root.join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.py"), script).unwrap();
    let text = format!(
        "id = \"{id}\"\nname = \"{id}\"\nversion = \"1\"\napi = 1\nentry = \"main.py\"\n{permissions}"
    );
    Plugin {
        id: id.into(),
        dir,
        source: Source::User,
        manifest: Manifest::parse(&text),
    }
}

/// Run the runner and the core's queue until the plugin is no longer running.
fn run_to_end(runner: &mut Runner, core: &AutomationCore, id: &str) -> Status {
    let registry = crate::commands::build_registry();
    let mut state = AppState::new();
    let until = Instant::now() + Duration::from_secs(30);
    while Instant::now() < until {
        core.poll(&mut state, &registry);
        runner.poll();
        if runner.status(id) != Status::Running {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    runner.status(id)
}

const READS_AND_IS_REFUSED: &str = r#"
import sys
import loricad
documents = loricad.documents()
assert "documents" in documents, documents
try:
    loricad.call("layers.apply_batch", document_id="x", operations=[])
except loricad.LoriCADError as e:
    print("refused:", e.code)
    sys.exit(0 if e.code == "scope_denied" else 4)
sys.exit(5)
"#;

#[test]
fn a_plugin_reads_through_its_own_socket_and_cannot_write_without_asking() {
    let root = temp("read");
    let env = env(&root);
    if !have_python(&env) {
        return;
    }
    let core = AutomationCore::new(fresh_instance_id(), Box::new(|| {}));
    let plugins = [plugin(&root, "reader", "", READS_AND_IS_REFUSED)];
    let mut runner = new_runner();
    runner.sync(&plugins, &["reader".to_string()], &core, &env);
    assert_eq!(runner.status("reader"), Status::Running);
    let end = run_to_end(&mut runner, &core, "reader");
    assert_eq!(end, Status::Finished, "{end:?}");
    // It is not started again until it is switched off and on.
    runner.sync(&plugins, &["reader".to_string()], &core, &env);
    assert_eq!(runner.status("reader"), Status::Finished);
    runner.sync(&plugins, &[], &core, &env);
    assert_eq!(runner.status("reader"), Status::Stopped);
    assert!(
        core.grants().iter().all(|(_, g)| !g.plugin),
        "its grant went with the connection"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_plugin_that_fails_shows_what_it_printed() {
    let root = temp("fail");
    let env = env(&root);
    if !have_python(&env) {
        return;
    }
    let core = AutomationCore::new(fresh_instance_id(), Box::new(|| {}));
    let script = "import sys\nprint('about to fail')\nsys.exit(3)\n";
    let plugins = [plugin(&root, "broken", "", script)];
    let mut runner = new_runner();
    runner.sync(&plugins, &["broken".to_string()], &core, &env);
    let Status::Failed(why) = run_to_end(&mut runner, &core, "broken") else {
        panic!("it should have failed");
    };
    assert!(
        why.contains("code 3") && why.contains("about to fail"),
        "{why}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_missing_program_and_a_missing_entry_are_failures_not_panics() {
    let root = temp("missing");
    let core = AutomationCore::new(fresh_instance_id(), Box::new(|| {}));
    let mut env = env(&root);
    let plugins = [plugin(&root, "ghost", "", "")];
    std::fs::remove_file(plugins[0].dir.join("main.py")).unwrap();
    let mut runner = new_runner();
    runner.sync(&plugins, &["ghost".to_string()], &core, &env);
    assert!(matches!(runner.status("ghost"), Status::Failed(w) if w.contains("entry")));

    let plugins = [plugin(&root, "nopython", "", "print(1)")];
    env.python = root.join("no-such-python");
    let mut runner = new_runner();
    runner.sync(&plugins, &["nopython".to_string()], &core, &env);
    assert!(matches!(runner.status("nopython"), Status::Failed(w) if w.contains("not found")));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_plugin_that_cannot_be_used_is_never_started() {
    let root = temp("unusable");
    let env = env(&root);
    let core = AutomationCore::new(fresh_instance_id(), Box::new(|| {}));
    let mut bad = plugin(&root, "newer", "", "print(1)");
    bad.manifest = Manifest::parse(
        "id = \"newer\"\nname = \"n\"\nversion = \"1\"\napi = 9\nentry = \"main.py\"\n",
    );
    let mut runner = new_runner();
    runner.sync(&[bad], &["newer".to_string()], &core, &env);
    assert_eq!(runner.status("newer"), Status::Stopped);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_plugin_with_packages_waits_for_them_and_then_runs_with_them() {
    let root = temp("deps");
    let env = env(&root);
    if !have_python(&env) {
        return;
    }
    let has_venv = std::process::Command::new(&env.python)
        .args(["-c", "import venv, ensurepip"])
        .output()
        .is_ok_and(|o| o.status.success());
    if !has_venv {
        return;
    }
    let core = AutomationCore::new(fresh_instance_id(), Box::new(|| {}));
    let mut found = plugin(
        &root,
        "needy",
        "",
        "import sys, lcdemo
sys.exit(0 if lcdemo.VALUE == 42 else 6)
",
    );
    super::venv::tests::write_wheel(&found.dir.join("wheels"));
    found.manifest = Manifest::parse(
        "id = \"needy\"
name = \"needy\"
version = \"1\"
api = 1
entry = \"main.py\"
dependencies = [\"lcdemo==1.0\"]
",
    );
    let plugins = [found];
    let mut runner = new_runner();
    runner.sync(&plugins, &["needy".to_string()], &core, &env);
    assert_eq!(runner.status("needy"), Status::Preparing);
    let until = Instant::now() + Duration::from_secs(120);
    while runner.status("needy") == Status::Preparing && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
        runner.sync(&plugins, &["needy".to_string()], &core, &env);
    }
    assert_eq!(runner.status("needy"), Status::Running);
    let end = run_to_end(&mut runner, &core, "needy");
    assert_eq!(end, Status::Finished, "{end:?}");
    let _ = std::fs::remove_dir_all(root);
}
