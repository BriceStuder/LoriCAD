//! A plugin's `plugin.toml`: who it is, which API it targets, what it runs
//! and what it asks for. Parsing and checking only; nothing here starts a
//! program.

use serde::Deserialize;

/// The plugin API this build speaks. A plugin states the version it was
/// written for; one newer than this build cannot be enabled.
pub const API_VERSION: u32 = 1;

/// Why a manifest cannot be used, as a sentence for the Plugins page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestError(pub String);

impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// The file name of a plugin's manifest, in the plugin's own folder.
pub const MANIFEST_FILE: &str = "plugin.toml";

/// What a plugin asks to do, in the terms of the MCP connection grants.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Permissions {
    /// Read the open drawings.
    pub read: bool,
    /// Change them (each change is an undo step).
    pub write: bool,
    /// Run commands and start them for the user to finish.
    pub commands: bool,
    /// Open, save and export files in the approved folders.
    pub files: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Stable name the app keeps its settings under: lowercase letters,
    /// digits, `-` and `_`, starting with a letter.
    pub id: String,
    pub name: String,
    pub version: String,
    /// The plugin API version it targets.
    pub api: u32,
    /// The script or program to start, relative to the plugin's folder.
    pub entry: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub permissions: Permissions,
    /// Python packages (pip requirement strings) the plugin needs.
    #[serde(default)]
    pub dependencies: Vec<String>,
}

impl Manifest {
    /// Read and check a manifest. The error is a sentence for the Plugins page.
    pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
        // The message is the cause; the rest of the error quotes the file.
        let manifest: Manifest =
            toml::from_str(text).map_err(|e| ManifestError(e.message().to_string()))?;
        manifest.check()?;
        Ok(manifest)
    }

    fn check(&self) -> Result<(), ManifestError> {
        if !valid_id(&self.id) {
            return Err(ManifestError(format!(
                "The id \"{}\" must be 1 to 64 lowercase letters, digits, - or _, starting with a letter",
                self.id
            )));
        }
        if self.name.trim().is_empty() {
            return Err(ManifestError("The name is empty".into()));
        }
        if self.version.trim().is_empty() {
            return Err(ManifestError("The version is empty".into()));
        }
        if self.api == 0 {
            return Err(ManifestError("The api version must be 1 or more".into()));
        }
        if !relative_path(&self.entry) {
            return Err(ManifestError(format!(
                "The entry \"{}\" must be a file inside the plugin's folder",
                self.entry
            )));
        }
        Ok(())
    }

    /// Whether this build can run it: it targets this API or an older one.
    pub fn compatible(&self) -> bool {
        self.api <= API_VERSION
    }
}

fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_lowercase())
        && id.len() <= 64
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// A path that stays inside its folder: not empty, not absolute (on either
/// system, so a manifest means the same on both), no `..`.
fn relative_path(path: &str) -> bool {
    let p = std::path::Path::new(path);
    !path.trim().is_empty()
        && !path.starts_with(['/', '\\'])
        && !path.contains(':')
        && !path.split(['/', '\\']).any(|part| part == "..")
        && p.components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"
id = "hello"
name = "Hello"
version = "0.1.0"
api = 1
entry = "main.py"
"#;

    #[test]
    fn a_minimal_manifest_reads() {
        let m = Manifest::parse(GOOD).unwrap();
        assert_eq!(m.id, "hello");
        assert_eq!(m.permissions, Permissions::default());
        assert!(m.dependencies.is_empty());
        assert!(m.compatible());
    }

    #[test]
    fn permissions_and_dependencies_read() {
        let text = format!(
            "{GOOD}dependencies = [\"shapely>=2\"]\n[permissions]\nread = true\nwrite = true\n"
        );
        let m = Manifest::parse(&text).unwrap();
        assert!(m.permissions.read && m.permissions.write);
        assert!(!m.permissions.files);
        assert_eq!(m.dependencies, ["shapely>=2"]);
    }

    #[test]
    fn a_newer_api_is_read_but_not_compatible() {
        let text = GOOD.replace("api = 1", "api = 99");
        assert!(!Manifest::parse(&text).unwrap().compatible());
    }

    #[test]
    fn bad_ids_are_refused() {
        for id in ["", "Hello", "1abc", "a b", "a/b", &"a".repeat(65)] {
            let text = GOOD.replace("hello", id);
            assert!(Manifest::parse(&text).is_err(), "{id:?}");
        }
    }

    #[test]
    fn an_entry_outside_the_folder_is_refused() {
        for entry in ["", "../x.py", "/etc/x", "\\x.py", "a/../../x.py", "C:/x.py"] {
            let text = GOOD.replace("main.py", entry);
            assert!(Manifest::parse(&text).is_err(), "{entry:?}");
        }
        let nested = GOOD.replace("main.py", "src/main.py");
        assert!(Manifest::parse(&nested).is_ok());
    }

    #[test]
    fn missing_and_unknown_fields_are_refused() {
        assert!(Manifest::parse("id = \"x\"").is_err());
        assert!(Manifest::parse(&format!("{GOOD}colour = \"red\"")).is_err());
        assert!(Manifest::parse(&format!("{GOOD}[permissions]\nroot = true")).is_err());
        assert!(Manifest::parse("not toml at all =").is_err());
    }
}
