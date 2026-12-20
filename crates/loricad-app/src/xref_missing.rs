//! The references a drawing could not show when it opened: what the window
//! that says so lists (`app/file_dialogs.rs`).
//!
//! A drawing keeps no copy of what it references, so a file that moved or was
//! renamed leaves a hole in it. The command line alone is easy to miss, and a
//! plan sent out without its background is a costly way to find out.

use std::path::{Path, PathBuf};

use loricad_commands::Reply;
use loricad_core::XrefLoadRequest;
use loricad_files::resolve;

use crate::state::AppState;

/// One reference that was not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MissingXref {
    /// Its name; one inside a source follows the reference that attaches it
    /// (`site|floors`).
    pub name: String,
    /// The path as it is saved.
    pub path: String,
    /// The file is there but could not be read.
    pub unreadable: bool,
}

/// The references of one drawing that were not read.
pub(crate) struct MissingXrefs {
    /// The drawing (`Doc::uid`).
    pub uid: u64,
    pub drawing: String,
    pub rows: Vec<MissingXref>,
}

/// What `reply` to `request` left out: the reference itself, or the files
/// its source attaches. Looks at the disk: for the worker that did the read.
pub(crate) fn missing_from(request: &XrefLoadRequest, reply: &Reply) -> Vec<MissingXref> {
    let host_dir = request.host_dir.as_deref().map(Path::new);
    let source = resolve(&request.source_path, host_dir).ok();
    let plan = match reply {
        Reply::XrefPlan(plan) => plan,
        Reply::XrefFailed(_) => {
            return vec![MissingXref {
                name: request.name.clone(),
                path: request.source_path.clone(),
                unreadable: source.is_some_and(|path| path.is_file()),
            }]
        }
        _ => return Vec::new(),
    };
    let nested = &plan.xref.report.nested;
    // Parents come first, so each name is made from one already there.
    let mut names: Vec<String> = Vec::with_capacity(nested.len());
    let mut out = Vec::new();
    for reference in nested {
        let parent = reference.parent.filter(|p| *p < names.len());
        let above = parent.map_or(&request.name, |p| &names[p]);
        let name = format!("{above}|{}", reference.name);
        // An overlay is never carried through an attachment.
        if !reference.loaded && !reference.kind.is_overlay() {
            let beside: Option<PathBuf> = match parent {
                Some(p) => Some(PathBuf::from(&nested[p].found)),
                None => source.clone(),
            };
            let dir = beside.as_deref().and_then(Path::parent);
            // One whose file is there was left out for another reason, such
            // as leading back to a drawing already open: nothing to repair.
            if !resolve(&reference.path, dir).is_ok_and(|path| path.is_file()) {
                out.push(MissingXref {
                    name: name.clone(),
                    path: reference.path.clone(),
                    unreadable: false,
                });
            }
        }
        names.push(name);
    }
    out
}

impl AppState {
    /// The references the user has still to be told about, for the window
    /// that lists them; those of a drawing closed meanwhile are forgotten.
    ///
    /// The window asks nothing, so it is not one of the dialogs that make
    /// commands wait (`modal_open`): a drawing opened by automation goes on.
    pub(crate) fn missing_xrefs(&mut self) -> Option<&MissingXrefs> {
        let docs = &self.docs;
        self.opens
            .missing
            .retain(|missing| docs.iter().any(|d| d.uid == missing.uid));
        self.opens.missing.first()
    }

    /// The window was closed; `palette`: to repair the paths, so show the
    /// External References palette on that drawing.
    pub(crate) fn answer_missing_xrefs(&mut self, palette: bool) {
        if self.opens.missing.is_empty() {
            return;
        }
        let missing = self.opens.missing.remove(0);
        if !palette {
            return;
        }
        if let Some(index) = self.docs.iter().position(|d| d.uid == missing.uid) {
            if index != self.active || self.home {
                self.show_document(index);
            }
            self.layout_request = Some(crate::dock::LayoutRequest::Show(
                crate::dock::PanelTab::Xrefs,
            ));
        }
    }
}
