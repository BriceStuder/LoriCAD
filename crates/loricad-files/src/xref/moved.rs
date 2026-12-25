//! Saved paths when the drawing that holds them is saved in another folder: a
//! relative path is written anew, so that it still names the same file.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use loricad_core::{path_problem, Document, XrefPathType};

use super::path::{format_saved_path, same_folder};

/// A drawing going from one folder to another, and what becomes of the paths
/// saved in it. A full path is never changed. A relative path or a bare file
/// name is written for the new folder or, when that shares no folder with the
/// file (another drive), in full.
#[derive(Clone, Debug)]
pub struct MovedHost {
    from: PathBuf,
    to: PathBuf,
    /// Paths whose file is missing where it was and present at the same path
    /// from the new folder: moving the drawing repairs them, so they stay.
    repaired: Vec<String>,
}

impl MovedHost {
    /// `None` when both files are in the same folder: no path changes.
    pub fn between(old_file: &Path, new_file: &Path) -> Option<Self> {
        let from = plain(old_file.parent()?);
        let to = plain(new_file.parent()?);
        (!same_folder(&from, &to)).then_some(Self {
            from,
            to,
            repaired: Vec::new(),
        })
    }

    /// Look on disk for the references of `document` that the new folder
    /// repairs. For a worker: a network path can be slow.
    pub fn look(&mut self, document: &Document) {
        let mut seen = HashMap::new();
        for saved in document.reference_paths() {
            seen.entry(saved).or_insert_with(|| {
                relative_path(saved).is_some_and(|path| {
                    !self.from.join(&path).is_file() && self.to.join(&path).is_file()
                })
            });
        }
        self.repaired = seen
            .into_iter()
            .filter(|(_, repaired)| *repaired)
            .map(|(saved, _)| saved.to_owned())
            .collect();
    }

    /// What `saved` becomes, or `None` when it stays as it is. Reads nothing
    /// from the disk.
    pub fn path(&self, saved: &str) -> Option<String> {
        if self.repaired.iter().any(|r| r == saved) {
            return None;
        }
        let file = without_dots(&self.from.join(relative_path(saved)?))?;
        let (path, _, _) = format_saved_path(&file, Some(&self.to), XrefPathType::Relative);
        (path != saved && path_problem(&path).is_none()).then_some(path)
    }
}

/// `saved` as a path to join to a folder, when it is relative to the drawing.
/// A path from another system that starts at a drive or a root is not.
pub(super) fn relative_path(saved: &str) -> Option<PathBuf> {
    let saved = saved.trim();
    let drive = saved.as_bytes().get(1) == Some(&b':');
    if drive || saved.starts_with(['/', '\\']) || path_problem(saved).is_some() {
        return None;
    }
    // A drawing from Windows, whose separators mean nothing here.
    Some(if cfg!(windows) {
        PathBuf::from(saved)
    } else {
        PathBuf::from(saved.replace('\\', "/"))
    })
}

/// `path` with `.` and `..` worked out from its spelling alone, so that a
/// missing file has one too. `None` when it climbs above the root.
pub(super) fn without_dots(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    return None;
                }
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

/// A folder without the `\\?\` Windows puts on a canonical path, which would
/// make one drive look like two.
pub(super) fn plain(folder: &Path) -> PathBuf {
    let text = folder.to_string_lossy();
    match (text.strip_prefix(r"\\?\UNC\"), text.strip_prefix(r"\\?\")) {
        (Some(share), _) => PathBuf::from(format!(r"\\{share}")),
        (None, Some(rest)) => PathBuf::from(rest),
        (None, None) => folder.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        PathBuf::from(if cfg!(windows) { "C:\\work" } else { "/work" })
    }

    fn moved(from: &str, to: &str) -> MovedHost {
        let file = |folder: &str| root().join(folder).join("plan.lcad");
        MovedHost::between(&file(from), &file(to)).unwrap()
    }

    fn text(parts: &[&str]) -> Option<String> {
        Some(parts.join(std::path::MAIN_SEPARATOR_STR))
    }

    #[test]
    fn relative_and_bare_paths_lead_to_the_same_file() {
        let host = moved("sheets", "sent/monday");
        assert_eq!(
            host.path("../parts/base.dxf"),
            text(&["..", "..", "parts", "base.dxf"])
        );
        assert_eq!(
            host.path("..\\parts\\base.dxf"),
            text(&["..", "..", "parts", "base.dxf"])
        );
        assert_eq!(
            host.path("base.dxf"),
            text(&["..", "..", "sheets", "base.dxf"])
        );
        assert_eq!(
            moved("sheets", "parts").path("../parts/base.dxf"),
            text(&["base.dxf"])
        );
    }

    #[test]
    fn full_empty_and_unreadable_paths_are_left_alone() {
        let host = moved("sheets", "sent");
        for saved in [
            "C:\\work\\base.dxf",
            "/work/base.dxf",
            "\\\\server\\share\\base.dxf",
            "https://example.com/base.dxf",
            "",
        ] {
            assert_eq!(host.path(saved), None, "{saved}");
        }
        let above = "../".repeat(9) + "base.dxf";
        assert_eq!(host.path(&above), None, "it climbs above the root");
    }

    #[test]
    fn a_file_that_shares_no_folder_gets_its_full_path() {
        let old = root().join("plan.lcad");
        let new = Path::new(if cfg!(windows) {
            "D:\\plans\\plan.lcad"
        } else {
            "/plans/plan.lcad"
        });
        let host = MovedHost::between(&old, new).unwrap();
        assert_eq!(
            host.path("base.dxf"),
            Some(root().join("base.dxf").to_string_lossy().into_owned())
        );
    }

    #[test]
    fn the_same_folder_changes_nothing() {
        let folder = root();
        assert!(MovedHost::between(&folder.join("a.lcad"), &folder.join("b.dxf")).is_none());
        #[cfg(windows)]
        assert!(MovedHost::between(
            Path::new(r"\\?\C:\Work\a.lcad"),
            Path::new(r"C:\work\b.lcad")
        )
        .is_none());
    }
}
