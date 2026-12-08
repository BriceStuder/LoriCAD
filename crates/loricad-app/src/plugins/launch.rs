//! What a plugin is started with: which program runs its entry, where the
//! `loricad` Python package is, and the scopes its permissions amount to.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use loricad_api::Scope;

use super::Permissions;

/// Where the things a plugin is started with are found.
#[derive(Clone, Debug)]
pub struct Env {
    /// The Python that runs a `.py` entry.
    pub python: PathBuf,
    /// The folder holding the `loricad` package, if it was found.
    pub sdk: Option<PathBuf>,
    /// The per-user runtime folder plugin sockets live in.
    pub run_dir: Option<PathBuf>,
    /// Where each plugin's own data folder is made, one folder per id.
    pub data_root: Option<PathBuf>,
    /// Where the Python environments of plugins with dependencies are made.
    pub venv_root: Option<PathBuf>,
}

impl Env {
    pub fn detect() -> Env {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf));
        Env {
            python: python(
                exe_dir.as_deref(),
                std::env::var_os("LORICAD_PYTHON").as_deref(),
            ),
            sdk: sdk_dir(
                exe_dir.as_deref(),
                std::env::var_os("LORICAD_SDK").as_deref(),
            ),
            run_dir: loricad_api::instance::directory(),
            data_root: crate::profile::app_data().map(|d| d.join("plugin_data")),
            venv_root: crate::profile::app_data().map(|d| d.join("plugin_venvs")),
        }
    }
}

/// The program and arguments that start a plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

/// The folders a package may have put `python/` and `sdk/` in: beside the
/// program (the zip, the tar.gz and the MSI) or in `../lib/loricad` (the
/// `.deb` and the AppImage, which keep the program in `bin`).
pub(super) fn runtime_homes(exe_dir: Option<&Path>) -> Vec<PathBuf> {
    exe_dir
        .map(|d| vec![d.to_path_buf(), d.join("../lib/loricad")])
        .unwrap_or_default()
}

/// The Python to use: the one named by `LORICAD_PYTHON`, else the one shipped
/// with the program (`python/`), else whatever the system calls Python.
pub fn python(exe_dir: Option<&Path>, named: Option<&std::ffi::OsStr>) -> PathBuf {
    if let Some(named) = named.filter(|n| !n.is_empty()) {
        return PathBuf::from(named);
    }
    for dir in runtime_homes(exe_dir) {
        for relative in ["python/python.exe", "python/bin/python3"] {
            let bundled = dir.join(relative);
            if bundled.is_file() {
                return bundled;
            }
        }
    }
    PathBuf::from(if cfg!(windows) { "python" } else { "python3" })
}

/// The folder that holds the `loricad` package: `LORICAD_SDK`, else `sdk/`
/// beside the program, else (in a development build) the repository's own.
pub fn sdk_dir(exe_dir: Option<&Path>, named: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    if let Some(named) = named.filter(|n| !n.is_empty()) {
        return Some(PathBuf::from(named));
    }
    if let Some(dir) = runtime_homes(exe_dir)
        .into_iter()
        .map(|d| d.join("sdk"))
        .find(|d| d.join("loricad").is_dir())
    {
        return Some(dir);
    }
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sdk/python");
    (cfg!(debug_assertions) && source.join("loricad").is_dir()).then_some(source)
}

/// How to start the plugin whose folder is `dir` and whose entry is `entry`:
/// a `.py` file runs under `python` (unbuffered, so its output reaches the
/// page as it is printed), anything else is run as it is.
pub fn program_for(dir: &Path, entry: &str, python: &Path) -> Program {
    let path = dir.join(entry);
    let is_python = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("py"));
    if is_python {
        Program {
            program: python.to_path_buf(),
            args: vec!["-u".into(), path.into_os_string()],
        }
    } else {
        Program {
            program: path,
            args: Vec::new(),
        }
    }
}

/// The scopes a plugin's permissions amount to. Reading is always allowed;
/// files are still limited to the folders the user approved for automation.
pub fn scopes_of(p: &Permissions) -> Vec<Scope> {
    let mut scopes = vec![Scope::DrawingRead];
    if p.write {
        scopes.extend([Scope::DrawingWrite, Scope::UiSelection]);
    }
    if p.commands {
        scopes.push(Scope::CommandInvoke);
    }
    if p.files {
        scopes.extend([Scope::FileRead, Scope::FileWrite]);
    }
    scopes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_python_wins_and_the_system_one_is_the_fallback() {
        let named = std::ffi::OsString::from("/opt/py/python3");
        assert_eq!(python(None, Some(&named)), PathBuf::from("/opt/py/python3"));
        let fallback = python(Some(Path::new("/no/such/dir")), None);
        assert!(fallback == Path::new("python") || fallback == Path::new("python3"));
    }

    #[test]
    fn a_python_beside_the_program_is_used() {
        let dir = std::env::temp_dir().join(format!("loricad_launch_{}", std::process::id()));
        let bundled = dir.join("python/bin/python3");
        let windows = dir.join("python/python.exe");
        std::fs::create_dir_all(bundled.parent().unwrap()).unwrap();
        std::fs::write(&bundled, "").unwrap();
        std::fs::write(&windows, "").unwrap();
        let found = python(Some(&dir), None);
        assert!(found == windows || found == bundled, "{found:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_runtime_in_lib_loricad_is_found_from_bin() {
        let dir = std::env::temp_dir().join(format!("loricad_lib_{}", std::process::id()));
        let bin = dir.join("bin");
        let home = dir.join("lib/loricad");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(home.join("python/bin")).unwrap();
        std::fs::create_dir_all(home.join("sdk/loricad")).unwrap();
        std::fs::write(home.join("python/bin/python3"), "").unwrap();
        let found = python(Some(&bin), None);
        assert!(found.ends_with("python/bin/python3"), "{found:?}");
        assert!(sdk_dir(Some(&bin), None).unwrap().ends_with("sdk"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_py_entry_runs_under_python_and_another_runs_as_it_is() {
        let dir = Path::new("plugins/hello");
        let py = program_for(dir, "main.py", Path::new("python"));
        assert_eq!(py.program, PathBuf::from("python"));
        assert_eq!(py.args[0], "-u");
        assert_eq!(py.args[1], dir.join("main.py").into_os_string());
        let exe = program_for(dir, "bin/tool", Path::new("python"));
        assert_eq!(exe.program, dir.join("bin/tool"));
        assert!(exe.args.is_empty());
    }

    #[test]
    fn permissions_become_scopes() {
        assert_eq!(scopes_of(&Permissions::default()), [Scope::DrawingRead]);
        let all = Permissions {
            read: true,
            write: true,
            commands: true,
            files: true,
        };
        let scopes = scopes_of(&all);
        for scope in [
            Scope::DrawingRead,
            Scope::DrawingWrite,
            Scope::UiSelection,
            Scope::CommandInvoke,
            Scope::FileRead,
            Scope::FileWrite,
        ] {
            assert!(scopes.contains(&scope), "{scope:?}");
        }
        assert!(!scopes_of(&Permissions {
            read: true,
            ..Default::default()
        })
        .contains(&Scope::DrawingWrite));
    }
}
