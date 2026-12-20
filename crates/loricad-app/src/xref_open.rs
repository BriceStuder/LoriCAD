//! Loading a drawing's external references when it opens, as AutoCAD does:
//! every reference the file keeps as shown is read, but not one the user
//! unloaded. No format keeps what a reference shows, only where it is, so
//! what is drawn is always the source as it is now.
//!
//! Each source is read and planned on a worker, one reference after the
//! other (a plan adds layers to the drawing the next one is planned
//! against), so a large source never freezes the window. What a read brings
//! is part of the drawing as opened: no undo step, and the drawing is not
//! marked modified. A source that cannot be read leaves its reference empty:
//! a line says why, and once every reference was tried a window lists those
//! that are missing (`xref_missing.rs`).

use loricad_canvas::{Camera, Space, View};
use loricad_commands::{Reply, Wording};
use loricad_core::{BlockId, XrefLoadRequest};
use loricad_ui::key;

use crate::io::Done;
use crate::state::AppState;
use crate::xref_missing::{missing_from, MissingXref, MissingXrefs};

/// The references still to read for each drawing opened.
#[derive(Default)]
pub(crate) struct XrefOpenLoads(Vec<OpenLoad>);

#[derive(Default)]
struct OpenLoad {
    /// The drawing (`Doc::uid`).
    uid: u64,
    /// Root blocks of the references not read yet, in table order.
    waiting: Vec<BlockId>,
    /// The read under way, if any.
    job: Option<Job>,
    /// The references that could not be read.
    missing: Vec<MissingXref>,
    /// Whether any was read.
    read: bool,
    /// The view as first shown, before the references were there.
    shown: Option<Camera>,
}

impl OpenLoad {
    /// Keep the view the drawing opened with, once it has one.
    fn note_view(&mut self, view: &View) {
        if self.shown.is_none() && !view.zoom_requested() {
            self.shown = Some(view.camera);
        }
    }
}

/// The read under way; its result names the drawing's revision it was
/// planned against.
struct Job {
    id: u64,
    block: BlockId,
}

const LOAD: &str = "Load external reference";

impl AppState {
    /// Read the references of the drawing `uid` that are to be shown but
    /// were not read: those of a drawing just opened.
    pub(crate) fn load_xrefs_at_open(&mut self, uid: u64) {
        let Some(doc) = self.docs.iter().find(|d| d.uid == uid) else {
            return;
        };
        let waiting: Vec<BlockId> = doc
            .session
            .document()
            .xrefs()
            .iter()
            .filter(|x| x.never_loaded())
            .map(|x| x.block)
            .collect();
        if waiting.is_empty() {
            return;
        }
        self.opens.xrefs.0.retain(|load| load.uid != uid);
        self.opens.xrefs.0.push(OpenLoad {
            uid,
            waiting,
            ..Default::default()
        });
        self.sync_xref_open();
    }

    /// Start the next read for each drawing whose read is done, and forget
    /// the drawings closed and the reads the user gave up on. Run every
    /// frame. Nothing starts while a command runs: it may be reading the
    /// drawing.
    pub(crate) fn sync_xref_open(&mut self) {
        let mut loads = std::mem::take(&mut self.opens.xrefs.0);
        let mut ended = Vec::new();
        loads.retain_mut(|load| {
            let Some(doc) = self.docs.iter().find(|d| d.uid == load.uid) else {
                if let Some(job) = &load.job {
                    self.io.cancel_job(job.id);
                }
                return false;
            };
            load.note_view(&doc.view);
            let goes_on = if let Some(job) = &load.job {
                // Not collected and not running: the user cancelled it.
                self.io.is_live(job.id)
            } else {
                if !self.command_running() {
                    self.start_xref_open(load);
                }
                load.job.is_some() || !load.waiting.is_empty()
            };
            if !goes_on {
                ended.push(std::mem::take(load));
            }
            goes_on
        });
        // A read finished inline (tests) may have added none; keep any
        // started meanwhile.
        loads.append(&mut self.opens.xrefs.0);
        self.opens.xrefs.0 = loads;
        for load in ended {
            self.end_xref_open(load);
        }
    }

    /// Every reference of a drawing was tried: show the whole of it, unless
    /// the user moved the view meanwhile, and list what is missing.
    fn end_xref_open(&mut self, load: OpenLoad) {
        let Some(doc) = self.docs.iter_mut().find(|d| d.uid == load.uid) else {
            return;
        };
        let untouched = load.shown.is_none_or(|shown| shown == doc.view.camera);
        if load.read && untouched && doc.view.space() == Space::Model && doc.block_edit.is_none() {
            doc.show_as_saved();
        }
        if !load.missing.is_empty() {
            self.opens.missing.push(MissingXrefs {
                uid: load.uid,
                drawing: doc.title.clone(),
                rows: load.missing,
            });
        }
    }

    /// Start reading the first waiting reference that still waits.
    fn start_xref_open(&mut self, load: &mut OpenLoad) {
        let Some(doc) = self.docs.iter().find(|d| d.uid == load.uid) else {
            return;
        };
        let host = doc.session.document();
        while !load.waiting.is_empty() {
            let block = load.waiting.remove(0);
            // Reloaded, unloaded or detached by the user meanwhile.
            let (Some(xref), Some(root)) = (host.xref(block), host.block(block)) else {
                continue;
            };
            if !xref.never_loaded() {
                continue;
            }
            let source = doc.references_from();
            let request = XrefLoadRequest {
                block: Some(block),
                name: root.name.clone(),
                source_path: xref.path.clone(),
                path_type: xref.path_type,
                kind: xref.kind,
                host_dir: source
                    .and_then(|p| p.parent())
                    .map(|dir| dir.to_string_lossy().into_owned()),
                host_path: source.map(|p| p.to_string_lossy().into_owned()),
            };
            let host = host.clone();
            let (uid, revision) = (load.uid, doc.session.revision());
            let id = self.io.submit_cancellable(move |cancelled| {
                let reply = crate::xref_load::read_and_plan(&host, &request, cancelled);
                Done::XrefOpened {
                    uid,
                    block,
                    revision,
                    missing: missing_from(&request, &reply),
                    reply: Box::new(reply),
                }
            });
            load.job = Some(Job { id, block });
            return;
        }
    }

    /// A finished read: put the reference in its drawing, or say why not.
    pub(crate) fn finish_xref_open(
        &mut self,
        uid: u64,
        block: BlockId,
        revision: u64,
        reply: Reply,
        missing: Vec<MissingXref>,
    ) {
        let Some(load) = self
            .opens
            .xrefs
            .0
            .iter_mut()
            .find(|l| l.uid == uid && l.job.as_ref().is_some_and(|j| j.block == block))
        else {
            return;
        };
        load.job = None;
        let Some(doc) = self.docs.iter_mut().find(|d| d.uid == uid) else {
            return;
        };
        if doc.session.revision() != revision || self.runner.is_some() {
            // Planned against a drawing that has changed since: plan again.
            load.waiting.insert(0, block);
            return;
        }
        let name = doc
            .session
            .document()
            .block(block)
            .map(|b| b.name.clone())
            .unwrap_or_default();
        for gone in missing.iter().filter(|m| !m.unreadable) {
            self.cmdline.say(
                Wording::new(
                    key!("External reference \"%{name}\" was not found: %{path}"),
                    &[],
                )
                .part("name", Wording::plain(gone.name.clone()))
                .part("path", Wording::plain(gone.path.clone())),
            );
        }
        let not_found = missing.iter().any(|m| m.name == name && !m.unreadable);
        load.missing.extend(missing);
        let why = match reply {
            Reply::XrefPlan(plan) => {
                let root = plan.root.clone();
                match doc.session.document().redefined_blocks((*root).clone()) {
                    Ok(redefinition) => {
                        let _ = doc.session.transaction_as_opened(LOAD, |tx| {
                            crate::cmd::xref_apply::reload_edits(tx, &plan, redefinition, LOAD);
                            Ok::<_, ()>(())
                        });
                        load.read = true;
                        return;
                    }
                    Err(why) => why.to_owned(),
                }
            }
            Reply::XrefFailed(_) if not_found => return,
            Reply::XrefFailed(why) => why,
            _ => return,
        };
        self.cmdline.say(
            Wording::new(
                key!("External reference \"%{name}\" was not loaded: %{why}."),
                &[],
            )
            .part("name", Wording::plain(name))
            .part("why", Wording::plain(why)),
        );
    }
}

#[cfg(test)]
#[path = "xref_open_tests.rs"]
mod tests;
