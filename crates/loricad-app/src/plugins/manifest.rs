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

/// The package schema this build reads (`format` in the manifest).
pub const FORMAT: u32 = 1;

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

/// Folders of the plugin's own that the app itself reads.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Content {
    /// Its blocks, one `.lcblock` file each, named after the block: what an
    /// insert the plugin adds may name (see `plugins/blocks.rs`).
    pub blocks: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// The package schema (see [`FORMAT`]); left out means 1.
    #[serde(default = "first_format")]
    pub format: u32,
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
    /// Where it is described, and where its source is (web addresses).
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub repository: String,
    /// The licence's SPDX identifier, such as `MIT`.
    #[serde(default)]
    pub licence: String,
    /// A PNG inside the plugin's folder, shown beside its name.
    #[serde(default)]
    pub icon: String,
    /// A few words that say what it is for.
    #[serde(default)]
    pub categories: Vec<String>,
    /// The oldest LoriCAD that runs it, as `0.5.0`.
    #[serde(default)]
    pub app_version: String,
    /// Buttons it puts in the ribbon (see `ribbon_decl.rs`).
    #[serde(default)]
    pub ribbon: Vec<super::ribbon_decl::RibbonItem>,
    /// Names it adds to the command line, and keys it takes (see `binding_decl.rs`).
    #[serde(default)]
    pub alias: Vec<super::binding_decl::AliasDecl>,
    #[serde(default)]
    pub shortcut: Vec<super::binding_decl::ShortcutDecl>,
    /// Items it adds to the right-click menu (see `menu_decl.rs`).
    #[serde(default)]
    pub menu: Vec<super::menu_decl::MenuItem>,
    #[serde(default)]
    pub content: Content,
    /// The types of object it makes (see `object_decl.rs`).
    #[serde(default)]
    pub object: Vec<super::object_decl::ObjectDecl>,
}

fn first_format() -> u32 {
    FORMAT
}

/// Most categories, and the longest.
const CATEGORIES_MAX: usize = 8;
const CATEGORY_MAX: usize = 24;

/// The numbers at the start of a version (`0.5.0-dev` is `[0, 5, 0]`).
pub fn numbers(version: &str) -> Vec<u64> {
    version
        .trim()
        .split(['.', '-', '+'])
        .map_while(|part| part.parse::<u64>().ok())
        .collect()
}

/// Whether version `a` is older than `b`, comparing their numbers.
pub fn older(a: &str, b: &str) -> bool {
    let (mut a, mut b) = (numbers(a), numbers(b));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    a < b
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
        if self.format == 0 || self.format > FORMAT {
            return Err(ManifestError(format!(
                "It uses package format {}, and this version of LoriCAD reads format {FORMAT}",
                self.format
            )));
        }
        if !self.content.blocks.is_empty() && !relative_path(&self.content.blocks) {
            return Err(ManifestError(format!(
                "The blocks folder \"{}\" must be inside the plugin's folder",
                self.content.blocks
            )));
        }
        if !self.icon.is_empty() && !relative_path(&self.icon) {
            return Err(ManifestError(format!(
                "The icon \"{}\" must be a file inside the plugin's folder",
                self.icon
            )));
        }
        for (name, address) in [
            ("homepage", &self.homepage),
            ("repository", &self.repository),
        ] {
            if !address.is_empty()
                && !address.starts_with("https://")
                && !address.starts_with("http://")
            {
                return Err(ManifestError(format!("The {name} must be a web address")));
            }
        }
        if self.categories.len() > CATEGORIES_MAX
            || self
                .categories
                .iter()
                .any(|c| c.trim().is_empty() || c.chars().count() > CATEGORY_MAX)
        {
            return Err(ManifestError(format!(
                "Categories are at most {CATEGORIES_MAX} words of at most {CATEGORY_MAX} characters"
            )));
        }
        if self.dependencies.len() > super::venv::DEPENDENCIES_MAX
            || !self
                .dependencies
                .iter()
                .all(|d| super::venv::requirement_ok(d))
        {
            return Err(ManifestError(format!(
                "Dependencies are at most {} plain package names, such as \"shapely>=2\"",
                super::venv::DEPENDENCIES_MAX
            )));
        }
        if !self.app_version.is_empty() && numbers(&self.app_version).is_empty() {
            return Err(ManifestError("The app_version must look like 0.5.0".into()));
        }
        super::ribbon_decl::check(&self.ribbon)?;
        super::binding_decl::check(&self.alias, &self.shortcut)?;
        super::menu_decl::check(&self.menu)?;
        super::object_decl::check(&self.object)?;
        let menu = self.menu.iter().flat_map(|i| &i.kinds);
        let kinds = menu.chain(self.ribbon.iter().flat_map(|i| &i.kinds));
        super::menu_decl::check_own_types(&self.id, &self.object, kinds)?;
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

    /// Whether this LoriCAD is new enough for it.
    pub fn app_is_new_enough(&self) -> bool {
        self.app_version.is_empty() || !older(env!("CARGO_PKG_VERSION"), &self.app_version)
    }
}

pub fn valid_id(id: &str) -> bool {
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
    fn the_package_fields_read_and_are_checked() {
        let text = format!(
            "{GOOD}format = 1
homepage = \"https://example.org\"
licence = \"MIT\"
icon = \"icon.png\"
categories = [\"measure\"]
app_version = \"0.1.0\"
"
        );
        let m = Manifest::parse(&text).unwrap();
        assert_eq!((m.icon.as_str(), m.licence.as_str()), ("icon.png", "MIT"));
        assert!(m.app_is_new_enough());
        for bad in [
            "format = 2",
            "format = 0",
            "icon = \"../icon.png\"",
            "homepage = \"file:///etc\"",
            "categories = [\"\"]",
            "app_version = \"soon\"",
        ] {
            assert!(
                Manifest::parse(&format!(
                    "{GOOD}{bad}
"
                ))
                .is_err(),
                "{bad}"
            );
        }
        let future = format!(
            "{GOOD}app_version = \"99.0.0\"
"
        );
        assert!(!Manifest::parse(&future).unwrap().app_is_new_enough());
    }

    #[test]
    fn versions_compare_by_their_numbers() {
        assert!(older("0.5.0", "0.10.0"));
        assert!(older("1.2", "1.2.1"));
        assert!(!older("1.2.0", "1.2"));
        assert!(!older("0.5.0-dev", "0.5.0"));
        assert!(!older("junk", "1.0"));
        assert_eq!(numbers("0.5.0-dev"), [0, 5, 0]);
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
    fn menu_items_are_read_and_checked() {
        let good = format!(
            "{GOOD}[[menu]]\ncommand = \"go\"\nwhen = \"selection\"\nkinds = [\"circle\"]\n"
        );
        assert_eq!(Manifest::parse(&good).unwrap().menu.len(), 1);
        let bad = format!("{GOOD}[[menu]]\ncommand = \"go\"\nkinds = [\"blob\"]\n");
        assert!(Manifest::parse(&bad).is_err());
    }

    #[test]
    fn aliases_and_shortcuts_are_read_and_checked() {
        let good = format!(
            "{GOOD}[[alias]]\nname = \"gg\"\ncommand = \"go\"\n[[shortcut]]\nkeys = \"Ctrl+Alt+G\"\ncommand = \"go\"\n"
        );
        let manifest = Manifest::parse(&good).unwrap();
        assert_eq!((manifest.alias.len(), manifest.shortcut.len()), (1, 1));
        let bad = format!("{GOOD}[[shortcut]]\nkeys = \"G\"\ncommand = \"go\"\n");
        assert!(
            Manifest::parse(&bad).is_err(),
            "a bare letter is no shortcut"
        );
    }

    #[test]
    fn ribbon_buttons_are_read_and_checked() {
        let good = format!("{GOOD}[[ribbon]]\ncommand = \"go\"\ntab = \"Tools\"\n");
        let manifest = Manifest::parse(&good).unwrap();
        assert_eq!(manifest.ribbon.len(), 1);
        let bad = format!("{GOOD}[[ribbon]]\ncommand = \"go\"\n");
        assert!(Manifest::parse(&bad).is_err(), "a tab is needed");
        let bad = format!("{GOOD}[[ribbon]]\ncommand = \"1\"\ntab = \"T\"\n");
        assert!(Manifest::parse(&bad).is_err(), "not a command name");
    }

    #[test]
    fn missing_and_unknown_fields_are_refused() {
        assert!(Manifest::parse("id = \"x\"").is_err());
        assert!(Manifest::parse(&format!("{GOOD}colour = \"red\"")).is_err());
        assert!(Manifest::parse(&format!("{GOOD}[permissions]\nroot = true")).is_err());
        assert!(Manifest::parse("not toml at all =").is_err());
    }
}
