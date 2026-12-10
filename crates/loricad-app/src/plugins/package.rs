//! Installing a plugin: from a `.lcplugin` (a zip) or from a folder, into the
//! folder of plugins the user installs. The package is unpacked beside its
//! destination first and only moved into place once its manifest has been read
//! and checked, so a bad package leaves nothing behind and a plugin that is
//! being replaced is never half-replaced.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use super::manifest::{older, Manifest, MANIFEST_FILE};

/// What a package may hold: files, bytes after unpacking, bytes in one file,
/// and how much one file may expand (checked from 1 MiB up).
pub const FILES_MAX: usize = 2_000;
pub const UNPACKED_MAX: u64 = 200 * 1024 * 1024;
pub const FILE_MAX: u64 = 100 * 1024 * 1024;
pub const RATIO_MAX: u64 = 200;
const RATIO_FROM: u64 = 1024 * 1024;

/// Why a package was not installed, as a sentence for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallError(pub String);

impl std::fmt::Display for InstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn refuse<T>(message: impl Into<String>) -> Result<T, InstallError> {
    Err(InstallError(message.into()))
}

fn io_error(what: &str, e: &io::Error) -> InstallError {
    InstallError(format!("{what}: {e}"))
}

/// What was installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub version: String,
    /// The version it replaced, if one was installed.
    pub replaced: Option<String>,
}

/// Counts what has been unpacked, against the limits.
#[derive(Default)]
struct Budget {
    files: usize,
    bytes: u64,
}

impl Budget {
    fn add_file(&mut self) -> Result<(), InstallError> {
        self.files += 1;
        if self.files > FILES_MAX {
            return refuse(format!("The package has more than {FILES_MAX} files."));
        }
        Ok(())
    }

    fn add_bytes(&mut self, n: u64) -> Result<(), InstallError> {
        self.bytes += n;
        if self.bytes > UNPACKED_MAX {
            return refuse("The package is too large once unpacked.");
        }
        Ok(())
    }
}

/// Copy at most `FILE_MAX` bytes of `from` to a new file, and say how many.
fn write_limited(from: &mut impl Read, to: &Path, budget: &mut Budget) -> Result<(), InstallError> {
    let mut out = File::create(to).map_err(|e| io_error("A file could not be written", &e))?;
    let mut limited = from.take(FILE_MAX + 1);
    let copied = io::copy(&mut limited, &mut out)
        .map_err(|e| io_error("A file could not be unpacked", &e))?;
    if copied > FILE_MAX {
        return refuse("A file in the package is too large.");
    }
    budget.add_bytes(copied)
}

fn unpack_zip(source: &Path, into: &Path) -> Result<(), InstallError> {
    let file = File::open(source).map_err(|e| io_error("The file cannot be opened", &e))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|_| InstallError("This is not a plugin package (it is not a zip file).".into()))?;
    let mut budget = Budget::default();
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|e| InstallError(format!("The package is damaged: {e}")))?;
        let Some(relative) = entry.enclosed_name() else {
            return refuse("The package has a file outside its own folder, so it is refused.");
        };
        if entry.is_symlink() {
            return refuse("The package has a link, which is not allowed.");
        }
        let target = into.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|e| io_error("A folder could not be made", &e))?;
            continue;
        }
        budget.add_file()?;
        let (size, packed) = (entry.size(), entry.compressed_size());
        if size >= RATIO_FROM && size / packed.max(1) > RATIO_MAX {
            return refuse("The package expands far more than a real one would, so it is refused.");
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| io_error("A folder could not be made", &e))?;
        }
        write_limited(&mut entry, &target, &mut budget)?;
    }
    Ok(())
}

fn copy_folder(from: &Path, to: &Path, budget: &mut Budget) -> Result<(), InstallError> {
    fs::create_dir_all(to).map_err(|e| io_error("A folder could not be made", &e))?;
    let entries = fs::read_dir(from).map_err(|e| io_error("The folder cannot be read", &e))?;
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let kind =
            fs::symlink_metadata(&path).map_err(|e| io_error("A file cannot be read", &e))?;
        if kind.file_type().is_symlink() {
            return refuse("The folder has a link, which is not allowed.");
        }
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_folder(&path, &target, budget)?;
        } else {
            budget.add_file()?;
            let mut file = File::open(&path).map_err(|e| io_error("A file cannot be read", &e))?;
            write_limited(&mut file, &target, budget)?;
        }
    }
    Ok(())
}

/// The folder that holds `plugin.toml`: the root, or the one folder in it.
fn manifest_root(unpacked: &Path) -> Result<PathBuf, InstallError> {
    if unpacked.join(MANIFEST_FILE).is_file() {
        return Ok(unpacked.to_path_buf());
    }
    let folders: Vec<PathBuf> = fs::read_dir(unpacked)
        .map_err(|e| io_error("The package cannot be read", &e))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    match folders.as_slice() {
        [only] if only.join(MANIFEST_FILE).is_file() => Ok(only.clone()),
        _ => refuse(format!("The package has no {MANIFEST_FILE} at its top.")),
    }
}

fn read_manifest(root: &Path) -> Result<Manifest, InstallError> {
    let text = fs::read_to_string(root.join(MANIFEST_FILE))
        .map_err(|e| io_error("plugin.toml cannot be read", &e))?;
    let manifest = Manifest::parse(&text).map_err(|e| InstallError(format!("plugin.toml: {e}")))?;
    if !manifest.compatible() {
        return refuse(format!(
            "It needs plugin API {}, and this version of LoriCAD has {}.",
            manifest.api,
            super::manifest::API_VERSION
        ));
    }
    if !manifest.app_is_new_enough() {
        return refuse(format!(
            "It needs LoriCAD {} or newer.",
            manifest.app_version
        ));
    }
    if !root.join(&manifest.entry).is_file() {
        return refuse(format!(
            "The entry \"{}\" is not in the package.",
            manifest.entry
        ));
    }
    if !manifest.icon.is_empty() && !root.join(&manifest.icon).is_file() {
        return refuse(format!(
            "The icon \"{}\" is not in the package.",
            manifest.icon
        ));
    }
    Ok(manifest)
}

/// A name for the half-made install, in the same folder so a move into place
/// stays on one disk.
fn staging_dir(plugins: &Path) -> PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    plugins.join(format!(".installing-{}-{n}", std::process::id()))
}

/// Whether `path` names a plugin package, by its extension.
pub fn is_package(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lcplugin"))
}

/// Install `source` (a `.lcplugin` file or a folder) into `plugins`.
/// `bundled` are the ids of the plugins that ship with the program, which a
/// user's plugin may not take.
pub fn install(
    source: &Path,
    plugins: &Path,
    bundled: &[String],
) -> Result<Installed, InstallError> {
    fs::create_dir_all(plugins).map_err(|e| io_error("The plugins folder cannot be made", &e))?;
    let stage = staging_dir(plugins);
    let result = unpack_and_place(source, plugins, &stage, bundled);
    let _ = fs::remove_dir_all(&stage);
    result
}

fn unpack_and_place(
    source: &Path,
    plugins: &Path,
    stage: &Path,
    bundled: &[String],
) -> Result<Installed, InstallError> {
    fs::create_dir_all(stage).map_err(|e| io_error("The plugins folder cannot be written", &e))?;
    if source.is_dir() {
        copy_folder(source, stage, &mut Budget::default())?;
    } else {
        unpack_zip(source, stage)?;
    }
    let root = manifest_root(stage)?;
    let manifest = read_manifest(&root)?;
    if bundled.contains(&manifest.id) {
        return refuse(format!(
            "A plugin that comes with LoriCAD already has the id \"{}\".",
            manifest.id
        ));
    }
    let dest = plugins.join(&manifest.id);
    let replaced = installed_version(&dest);
    if let Some(old) = &replaced {
        if older(&manifest.version, old) {
            return refuse(format!(
                "Version {} is older than the {old} that is installed. Remove that first to install this one.",
                manifest.version
            ));
        }
    }
    place(&root, &dest)?;
    Ok(Installed {
        id: manifest.id,
        name: manifest.name,
        version: manifest.version,
        replaced,
    })
}

/// The version of the plugin installed in `dir`, if there is one.
fn installed_version(dir: &Path) -> Option<String> {
    let text = fs::read_to_string(dir.join(MANIFEST_FILE)).ok()?;
    Some(Manifest::parse(&text).ok()?.version)
}

/// Move `from` to `dest`, keeping what was there until the move is done.
fn place(from: &Path, dest: &Path) -> Result<(), InstallError> {
    let aside = dest.with_extension(format!("old-{}", std::process::id()));
    let had = dest.exists();
    if had {
        fs::rename(dest, &aside).map_err(|e| {
            io_error(
                "The installed plugin cannot be replaced (is it running?)",
                &e,
            )
        })?;
    }
    if let Err(e) = fs::rename(from, dest) {
        if had {
            let _ = fs::rename(&aside, dest);
        }
        return Err(io_error("The plugin could not be put in place", &e));
    }
    if had {
        let _ = fs::remove_dir_all(&aside);
    }
    Ok(())
}

/// Delete the installed plugin in `dir`, which must be inside `plugins`.
pub fn remove(dir: &Path, plugins: &Path) -> Result<(), InstallError> {
    let (Ok(dir), Ok(plugins)) = (dir.canonicalize(), plugins.canonicalize()) else {
        return refuse("The plugin's folder cannot be found.");
    };
    if dir == plugins || !dir.starts_with(&plugins) {
        return refuse("Only a plugin you installed can be removed.");
    }
    // A plugin that ran in its own environment is started through a launcher on Windows, so the
    // real Python can outlive the launcher we killed by a moment and still hold the folder.
    let mut result = fs::remove_dir_all(&dir);
    for _ in 0..REMOVE_RETRIES {
        if result.is_ok() || !dir.exists() {
            return Ok(());
        }
        std::thread::sleep(REMOVE_WAIT);
        result = fs::remove_dir_all(&dir);
    }
    result.map_err(|e| io_error("The plugin could not be removed (is it running?)", &e))
}

/// How often, and how long between tries, `remove` retries a folder that is still in use.
const REMOVE_RETRIES: u32 = 10;
const REMOVE_WAIT: std::time::Duration = std::time::Duration::from_millis(200);

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const MANIFEST: &str = "id = \"demo\"\nname = \"Demo\"\nversion = \"1.0.0\"\napi = 1\nentry = \"main.py\"\nicon = \"icon.png\"\n";

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lc_package_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn packages_are_told_by_extension() {
        assert!(is_package(Path::new("a/b.lcplugin")));
        assert!(is_package(Path::new("B.LCPLUGIN")));
        assert!(!is_package(Path::new("b.lcad")));
        assert!(!is_package(Path::new("lcplugin")));
    }

    /// A zip of `files`, written to `dir/name`.
    fn zip_of(dir: &Path, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let path = dir.join(name);
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        for (file, bytes) in files {
            zip.start_file(*file, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    fn good(manifest: &str) -> Vec<(&'static str, Vec<u8>)> {
        vec![
            ("plugin.toml", manifest.as_bytes().to_vec()),
            ("main.py", b"print(1)".to_vec()),
            ("icon.png", b"not really a png".to_vec()),
            ("assets/data.json", b"{}".to_vec()),
        ]
    }

    fn as_refs<'a>(files: &'a [(&'static str, Vec<u8>)]) -> Vec<(&'static str, &'a [u8])> {
        files.iter().map(|(n, b)| (*n, b.as_slice())).collect()
    }

    fn leftovers(plugins: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(plugins)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_package_installs_with_its_extra_files() {
        let root = temp("ok");
        let files = good(MANIFEST);
        let pkg = zip_of(&root, "demo.lcplugin", &as_refs(&files));
        let plugins = root.join("plugins");
        let done = install(&pkg, &plugins, &[]).unwrap();
        assert_eq!(
            (done.id.as_str(), done.version.as_str(), done.replaced),
            ("demo", "1.0.0", None)
        );
        assert!(plugins.join("demo/main.py").is_file());
        assert!(plugins.join("demo/assets/data.json").is_file());
        assert_eq!(leftovers(&plugins), ["demo"], "nothing is left half-made");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_package_may_be_a_zipped_folder() {
        let root = temp("wrapped");
        let files: Vec<(String, Vec<u8>)> = good(MANIFEST)
            .into_iter()
            .map(|(n, b)| (format!("demo-1.0/{n}"), b))
            .collect();
        let refs: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect();
        let pkg = zip_of(&root, "w.lcplugin", &refs);
        install(&pkg, &root.join("plugins"), &[]).unwrap();
        assert!(root.join("plugins/demo/main.py").is_file());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_folder_installs_too() {
        let root = temp("folder");
        let src = root.join("src");
        fs::create_dir_all(src.join("assets")).unwrap();
        for (n, b) in good(MANIFEST) {
            fs::write(src.join(n), b).unwrap();
        }
        install(&src, &root.join("plugins"), &[]).unwrap();
        assert!(root.join("plugins/demo/assets/data.json").is_file());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_file_outside_the_folder_is_refused_and_nothing_is_left() {
        let root = temp("slip");
        let pkg = zip_of(
            &root,
            "bad.lcplugin",
            &[("plugin.toml", MANIFEST.as_bytes()), ("../evil.txt", b"x")],
        );
        let plugins = root.join("plugins");
        let error = install(&pkg, &plugins, &[]).unwrap_err();
        assert!(error.0.contains("outside"), "{error}");
        assert!(!root.join("evil.txt").exists());
        assert!(leftovers(&plugins).is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_file_that_expands_absurdly_or_too_many_files_are_refused() {
        let root = temp("bomb");
        let zeros = vec![0u8; 8 * 1024 * 1024];
        let pkg = zip_of(
            &root,
            "bomb.lcplugin",
            &[("plugin.toml", MANIFEST.as_bytes()), ("big.bin", &zeros)],
        );
        assert!(install(&pkg, &root.join("plugins"), &[])
            .unwrap_err()
            .0
            .contains("expands"));
        let names: Vec<String> = (0..=FILES_MAX).map(|n| format!("f{n}.txt")).collect();
        let many: Vec<(&str, &[u8])> = names
            .iter()
            .map(|n| (n.as_str(), b"x".as_slice()))
            .collect();
        let pkg = zip_of(&root, "many.lcplugin", &many);
        assert!(install(&pkg, &root.join("plugins"), &[])
            .unwrap_err()
            .0
            .contains("files"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_bad_package_is_explained() {
        let root = temp("bad");
        let plugins = root.join("plugins");
        let not_zip = root.join("x.lcplugin");
        fs::write(&not_zip, "hello").unwrap();
        assert!(install(&not_zip, &plugins, &[])
            .unwrap_err()
            .0
            .contains("not a zip"));
        let no_manifest = zip_of(&root, "n.lcplugin", &[("main.py", b"1")]);
        assert!(install(&no_manifest, &plugins, &[])
            .unwrap_err()
            .0
            .contains("plugin.toml"));
        let no_entry = zip_of(
            &root,
            "e.lcplugin",
            &[("plugin.toml", MANIFEST.as_bytes()), ("icon.png", b"x")],
        );
        assert!(install(&no_entry, &plugins, &[])
            .unwrap_err()
            .0
            .contains("entry"));
        let no_icon = zip_of(
            &root,
            "i.lcplugin",
            &[("plugin.toml", MANIFEST.as_bytes()), ("main.py", b"1")],
        );
        assert!(install(&no_icon, &plugins, &[])
            .unwrap_err()
            .0
            .contains("icon"));
        assert!(leftovers(&plugins).is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_newer_version_replaces_and_an_older_one_is_refused() {
        let root = temp("version");
        let plugins = root.join("plugins");
        let make = |version: &str, name: &str| {
            let manifest = MANIFEST.replace("1.0.0", version);
            let files = good(&manifest);
            zip_of(&root, name, &as_refs(&files))
        };
        install(&make("1.0.0", "a.lcplugin"), &plugins, &[]).unwrap();
        let done = install(&make("1.1.0", "b.lcplugin"), &plugins, &[]).unwrap();
        assert_eq!(done.replaced.as_deref(), Some("1.0.0"));
        let error = install(&make("0.9.0", "c.lcplugin"), &plugins, &[]).unwrap_err();
        assert!(error.0.contains("older"), "{error}");
        assert_eq!(
            installed_version(&plugins.join("demo")).as_deref(),
            Some("1.1.0")
        );
        assert_eq!(leftovers(&plugins), ["demo"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_plugin_cannot_take_a_bundled_id() {
        let root = temp("bundled");
        let files = good(MANIFEST);
        let pkg = zip_of(&root, "d.lcplugin", &as_refs(&files));
        let error = install(&pkg, &root.join("plugins"), &["demo".to_string()]).unwrap_err();
        assert!(error.0.contains("comes with"), "{error}");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn remove_deletes_only_inside_the_plugins_folder() {
        let root = temp("remove");
        let plugins = root.join("plugins");
        let files = good(MANIFEST);
        install(
            &zip_of(&root, "d.lcplugin", &as_refs(&files)),
            &plugins,
            &[],
        )
        .unwrap();
        assert!(remove(&root, &plugins).is_err(), "outside");
        assert!(remove(&plugins, &plugins).is_err(), "the folder itself");
        remove(&plugins.join("demo"), &plugins).unwrap();
        assert!(!plugins.join("demo").exists());
        let _ = fs::remove_dir_all(root);
    }
}
