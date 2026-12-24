//! Saved paths going from one drawing to another by the clipboard: in full
//! while they travel, then written for the drawing they arrive in. Nothing
//! here reads the disk.

use std::path::{Path, PathBuf};

use loricad_core::{path_problem, Document, XrefPathType};

use super::moved::{plain, relative_path, without_dots};
use super::path::{format_saved_path, same_folder};

/// The full path of the file `saved` names in a drawing in `folder`, or
/// `None` when it stays as it is: a full path already, or a relative one in a
/// drawing with no folder.
pub fn full_saved_path(saved: &str, folder: Option<&Path>) -> Option<String> {
    let file = without_dots(&plain(folder?).join(relative_path(saved)?))?;
    let full = file.to_string_lossy().into_owned();
    path_problem(&full).is_none().then_some(full)
}

/// How the pictures of one drawing are written in it: with the path it has
/// for the same file already, or in the form new references take.
pub struct CarriedPaths {
    folder: Option<PathBuf>,
    form: XrefPathType,
    /// The drawing's picture files, in full, and how it spells them.
    known: Vec<(PathBuf, String)>,
}

impl CarriedPaths {
    pub fn into(document: &Document, folder: Option<&Path>, form: XrefPathType) -> Self {
        let folder = folder.map(plain);
        let known = (document.raster_defs().iter())
            .map(|def| {
                let full = full_saved_path(&def.path, folder.as_deref());
                let file = full.unwrap_or_else(|| def.path.clone());
                (PathBuf::from(file), def.path.clone())
            })
            .collect();
        Self {
            folder,
            form,
            known,
        }
    }

    /// What the full path `full` becomes, or `None` when it stays as it is.
    pub fn path(&self, full: &str) -> Option<String> {
        let file = Path::new(full);
        if let Some((_, saved)) = self.known.iter().find(|(f, _)| same_folder(f, file)) {
            return Some(saved.clone());
        }
        let folder = self.folder.as_deref()?;
        if !file.is_absolute() {
            return None;
        }
        // A bare name is only looked for beside the drawing.
        let beside = file.parent().is_some_and(|dir| same_folder(dir, folder));
        if self.form == XrefPathType::NoPath && !beside {
            return None;
        }
        let (path, _, _) = format_saved_path(file, Some(folder), self.form);
        (path != full && path_problem(&path).is_none()).then_some(path)
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{RasterImageDef, RasterImageDefId, RasterResolutionUnits};

    use super::*;

    fn work(parts: &[&str]) -> PathBuf {
        let root = PathBuf::from(if cfg!(windows) { "C:\\work" } else { "/work" });
        parts.iter().fold(root, |path, part| path.join(part))
    }

    fn text(path: PathBuf) -> String {
        path.to_string_lossy().into_owned()
    }

    fn with_picture(path: &str) -> Document {
        let mut doc = Document::default();
        doc.push_raster_def(RasterImageDef {
            id: RasterImageDefId(1),
            name: "logo".to_owned(),
            path: path.to_owned(),
            size_px: (1, 1),
            pixel_size: (1.0, 1.0),
            loaded: true,
            resolution_units: RasterResolutionUnits::None,
        });
        doc
    }

    #[test]
    fn a_relative_path_travels_in_full_and_any_other_as_it_is() {
        let sheets = work(&["sheets"]);
        let logo = text(work(&["images", "logo.png"]));
        assert_eq!(
            full_saved_path("../images/logo.png", Some(&sheets)),
            Some(logo.clone())
        );
        assert_eq!(full_saved_path(&logo, Some(&sheets)), None);
        assert_eq!(full_saved_path("logo.png", None), None);
    }

    #[test]
    fn a_path_is_written_for_the_drawing_it_arrives_in() {
        let (folder, logo) = (
            work(&["sent", "monday"]),
            text(work(&["images", "logo.png"])),
        );
        let doc = Document::default();
        let into = |folder: Option<&Path>, form| CarriedPaths::into(&doc, folder, form).path(&logo);
        let relative = ["..", "..", "images", "logo.png"].join(std::path::MAIN_SEPARATOR_STR);
        assert_eq!(into(Some(&folder), XrefPathType::Relative), Some(relative));
        assert_eq!(into(Some(&folder), XrefPathType::Full), None);
        assert_eq!(into(None, XrefPathType::Relative), None, "never saved");
        assert_eq!(
            into(Some(&folder), XrefPathType::NoPath),
            None,
            "a bare name would not find it"
        );
        assert_eq!(
            into(Some(&work(&["images"])), XrefPathType::NoPath),
            Some("logo.png".to_owned())
        );
    }

    #[test]
    fn a_file_the_drawing_has_keeps_the_path_it_has_there() {
        let doc = with_picture("../images/logo.png");
        let sheets = work(&["sheets"]);
        let paths = CarriedPaths::into(&doc, Some(&sheets), XrefPathType::Full);
        assert_eq!(
            paths.path(&text(work(&["images", "logo.png"]))),
            Some("../images/logo.png".to_owned())
        );
    }
}
