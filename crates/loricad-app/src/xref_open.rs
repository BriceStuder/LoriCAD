//! Loading a drawing's external references when it opens, as AutoCAD does:
//! every reference the file keeps as shown is read, but not one the user
//! unloaded. DXF and DWG keep the reference and not its content, so without
//! this nothing of it would show until the user reloaded it.
//!
//! Each source is read and planned on a worker, one reference after the
//! other (a plan adds layers to the drawing the next one is planned
//! against), so a large source never freezes the window. What a read brings
//! is part of the drawing as opened: no undo step, and the drawing is not
//! marked modified. A source that cannot be read leaves its reference as it
//! was: the External References palette shows why, and one line says it.

use loricad_commands::{Reply, Wording};
use loricad_core::{BlockId, XrefLoadRequest};
use loricad_ui::key;

use crate::io::Done;
use crate::state::AppState;

/// The references still to read for each drawing opened.
#[derive(Default)]
pub(crate) struct XrefOpenLoads(Vec<OpenLoad>);

struct OpenLoad {
    /// The drawing (`Doc::uid`).
    uid: u64,
    /// Root blocks of the references not read yet, in table order.
    waiting: Vec<BlockId>,
    /// The read under way, if any.
    job: Option<Job>,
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
    /// were not read: those of a DXF or DWG file just opened.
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
            job: None,
        });
        self.sync_xref_open();
    }

    /// Start the next read for each drawing whose read is done, and forget
    /// the drawings closed and the reads the user gave up on. Run every
    /// frame. Nothing starts while a command runs: it may be reading the
    /// drawing.
    pub(crate) fn sync_xref_open(&mut self) {
        let mut loads = std::mem::take(&mut self.opens.xrefs.0);
        loads.retain_mut(|load| {
            if !self.docs.iter().any(|d| d.uid == load.uid) {
                if let Some(job) = &load.job {
                    self.io.cancel_job(job.id);
                }
                return false;
            }
            if let Some(job) = &load.job {
                // Not collected and not running: the user cancelled it.
                return self.io.is_live(job.id);
            }
            if !self.command_running() {
                self.start_xref_open(load);
            }
            load.job.is_some() || !load.waiting.is_empty()
        });
        // A read finished inline (tests) may have added none; keep any
        // started meanwhile.
        loads.append(&mut self.opens.xrefs.0);
        self.opens.xrefs.0 = loads;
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
            let source = doc.source_path();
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
            let id = self
                .io
                .submit_cancellable(move |cancelled| Done::XrefOpened {
                    uid,
                    block,
                    revision,
                    reply: Box::new(crate::xref_load::read_and_plan(&host, &request, cancelled)),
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
        let why = match reply {
            Reply::XrefPlan(plan) => {
                let root = plan.root.clone();
                match doc.session.document().redefined_blocks((*root).clone()) {
                    Ok(redefinition) => {
                        let _ = doc.session.transaction_as_opened(LOAD, |tx| {
                            crate::cmd::xref_apply::reload_edits(tx, &plan, redefinition, LOAD);
                            Ok::<_, ()>(())
                        });
                        return;
                    }
                    Err(why) => why.to_owned(),
                }
            }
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
