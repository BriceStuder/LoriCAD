//! Finding plugins on disk: the folder beside the program (bundled) and the
//! one in the per-user data folder (installed by the user).

use std::path::{Path, PathBuf};

use super::manifest::{Manifest, ManifestError, MANIFEST_FILE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Bundled,
    User,
}

/// One plugin folder as the Plugins page lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plugin {
    /// The manifest's id, or the folder's name when the manifest is unusable.
    pub id: String,
    pub dir: PathBuf,
    pub source: Source,
    /// What was read, or why it cannot be used.
    pub manifest: Result<Manifest, ManifestError>,
}

impl Plugin {
    /// The name to show: the manifest's, or the folder's.
    pub fn title(&self) -> &str {
        match &self.manifest {
            Ok(m) => &m.name,
            Err(_) => &self.id,
        }
    }

    /// Why it cannot be enabled, if it cannot.
    pub fn problem(&self) -> Option<String> {
        match &self.manifest {
            Err(e) => Some(e.to_string()),
            Ok(m) if !m.compatible() => Some(format!(
                "Needs plugin API {}, this version of LoriCAD has {}",
                m.api,
                super::manifest::API_VERSION
            )),
            Ok(m) if !m.app_is_new_enough() => {
                Some(format!("Needs LoriCAD {} or newer", m.app_version))
            }
            Ok(_) => None,
        }
    }
}

/// The folder of plugins that ship with the program: `plugins/` beside it or
/// in `../lib/loricad` (see `launch::runtime_homes`), and in a development
/// build the repository's own.
pub fn bundled_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?;
    let shipped = super::launch::runtime_homes(Some(exe_dir))
        .into_iter()
        .map(|home| home.join("plugins"))
        .find(|dir| dir.is_dir());
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    shipped
        .or_else(|| (cfg!(debug_assertions) && source.is_dir()).then_some(source))
        .or_else(|| Some(exe_dir.join("plugins")))
}

/// The folder the user installs plugins into.
pub fn user_dir() -> Option<PathBuf> {
    Some(crate::profile::app_data()?.join("plugins"))
}

/// Every plugin folder in the two places, bundled ones first, each group by
/// name. A folder without a `plugin.toml` is not a plugin and is skipped. A
/// user plugin whose id a bundled one already has is listed with a problem
/// and is never started.
pub fn discover(bundled: Option<&Path>, user: Option<&Path>) -> Vec<Plugin> {
    let mut found = Vec::new();
    for (dir, source) in [(bundled, Source::Bundled), (user, Source::User)] {
        if let Some(dir) = dir {
            found.extend(scan(dir, source));
        }
    }
    let mut seen: Vec<String> = Vec::new();
    for plugin in &mut found {
        if plugin.manifest.is_err() {
            continue;
        }
        if seen.contains(&plugin.id) {
            plugin.manifest = Err(ManifestError(format!(
                "Another plugin already has the id \"{}\"",
                plugin.id
            )));
        } else {
            seen.push(plugin.id.clone());
        }
    }
    found
}

fn scan(root: &Path, source: Source) -> Vec<Plugin> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut plugins: Vec<Plugin> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.join(MANIFEST_FILE).is_file())
        .map(|dir| read(dir, source))
        .collect();
    plugins.sort_by_key(|p| (p.title().to_lowercase(), p.id.clone()));
    plugins
}

fn read(dir: PathBuf, source: Source) -> Plugin {
    let folder = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let manifest = std::fs::read_to_string(dir.join(MANIFEST_FILE))
        .map_err(|e| ManifestError(format!("plugin.toml cannot be read: {e}")))
        .and_then(|text| Manifest::parse(&text));
    let id = match &manifest {
        Ok(m) => m.id.clone(),
        Err(_) => folder,
    };
    Plugin {
        id,
        dir,
        source,
        manifest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(root: &Path, folder: &str, id: &str, api: u32) {
        let dir = root.join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(MANIFEST_FILE),
            format!(
                "id = \"{id}\"\nname = \"{id} plugin\"\nversion = \"1\"\napi = {api}\nentry = \"main.py\"\n"
            ),
        )
        .unwrap();
    }

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("loricad_plugins_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn bundled_come_first_then_user_each_by_name() {
        let root = temp("order");
        let (b, u) = (root.join("b"), root.join("u"));
        plugin(&b, "z", "zeta", 1);
        plugin(&b, "a", "alpha", 1);
        plugin(&u, "m", "mine", 1);
        let ids: Vec<_> = discover(Some(&b), Some(&u))
            .into_iter()
            .map(|p| (p.id, p.source))
            .collect();
        assert_eq!(
            ids,
            [
                ("alpha".to_string(), Source::Bundled),
                ("zeta".to_string(), Source::Bundled),
                ("mine".to_string(), Source::User),
            ]
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_folder_without_a_manifest_is_skipped_and_a_bad_one_is_listed() {
        let root = temp("bad");
        std::fs::create_dir_all(root.join("empty")).unwrap();
        std::fs::create_dir_all(root.join("broken")).unwrap();
        std::fs::write(root.join("broken").join(MANIFEST_FILE), "id = ").unwrap();
        let found = discover(None, Some(&root));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "broken");
        assert!(found[0].problem().is_some());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_user_plugin_cannot_take_a_bundled_id() {
        let root = temp("dup");
        let (b, u) = (root.join("b"), root.join("u"));
        plugin(&b, "x", "same", 1);
        plugin(&u, "y", "same", 1);
        let found = discover(Some(&b), Some(&u));
        assert!(found[0].problem().is_none());
        assert!(found[1].problem().unwrap().contains("already"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_newer_api_is_listed_with_a_reason() {
        let root = temp("api");
        plugin(&root, "p", "future", 99);
        let found = discover(None, Some(&root));
        assert!(found[0].problem().unwrap().contains("99"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn missing_folders_give_nothing() {
        assert!(discover(Some(Path::new("/no/such/dir")), None).is_empty());
    }
}
