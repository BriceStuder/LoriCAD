//! Asking plugins about an edit to objects that carry their data ("Reviews"
//! in `docs/ARCHITECTURE.md`). The edit is in the drawing already; the
//! plugin's answer amends that undo step, or takes it back. A command waits
//! here, on its own thread, for as long as the plugin takes or until the user
//! presses Esc; for any other edit the wait is in the background
//! (`review_watch.rs`).

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use loricad_api::ids::WireId;
use loricad_api::plugin_data_ops::{FIND_PAGE_BYTES, FIND_PAGE_MAX};
use loricad_api::ErrorCode;
use loricad_commands::{
    Cancelled, Editor, Effect, EffectKind, Provenance, Reviewer, Reviews, StepReview, Verdict,
    Wording,
};
use loricad_core::EntityId;
use loricad_ui::key;
use serde_json::{json, Value};

use super::call::{hold, Ending};
use super::call_data::parsed;
use super::call_edits::{commit, Into, Pending};
use super::call_refs::size;
use super::call_set::is_newer;
use super::object_decl::ObjectDecl;
use super::port::{Port, Step, What};
use super::Hub;

/// How often a wait looks to see whether it is over.
const LOOK: Duration = Duration::from_millis(50);
/// How long a plugin may take before the user is told what is being waited for.
const PATIENCE: Duration = Duration::from_secs(1);

/// Asks the plugins in `hub` about the edits of one drawing.
pub(super) struct PluginReviewer {
    pub(super) hub: Arc<Hub>,
    /// The drawing's uid.
    pub(super) document: u64,
    /// No command is waiting: the user is elsewhere.
    pub(super) background: bool,
}

/// What a command in the drawing `document` needs to have its edits reviewed.
pub(crate) fn for_commands(hub: &Arc<Hub>, document: u64) -> Reviews {
    Reviews(Arc::new(PluginReviewer {
        hub: Arc::clone(hub),
        document,
        background: false,
    }))
}

/// How a plugin's part of a review came out.
enum Said {
    /// It dealt with the edit.
    Done,
    /// It could not: it failed, stopped, or was too late.
    Not,
    /// It refused the edit, which is gone.
    Refused,
}

/// What asking a plugin comes to, before asking it.
pub(super) enum Ask {
    Port(Arc<Port>),
    /// It made the edit, or does not review edits.
    NoNeed,
    /// It is not running: what it would have reviewed keeps the mark.
    Absent,
}

/// Whom to ask about `owner`'s objects in a step made by `made_by`.
pub(super) fn whom(hub: &Hub, owner: &str, made_by: Provenance) -> Ask {
    if let Provenance::Automation(grant) = made_by {
        if hub.plugin_of(grant).is_some_and(|id| id == owner) {
            return Ask::NoNeed;
        }
    }
    match hub.port(owner).map(|port| (port.reviewing(), port)) {
        Some((Some(true), port)) => Ask::Port(port),
        Some((Some(false), _)) => Ask::NoNeed,
        Some((None, _)) | None => Ask::Absent,
    }
}

impl Reviewer for PluginReviewer {
    fn review(&self, ed: &Editor, step: StepReview) -> Result<Verdict, Cancelled> {
        let mut reviewed = Vec::new();
        for (owner, effects) in &step.effects {
            let said = match whom(&self.hub, owner, step.made_by) {
                Ask::Port(port) => self.ask(ed, &port, &step, effects)?,
                Ask::NoNeed => Said::Done,
                Ask::Absent => Said::Not,
            };
            match said {
                Said::Done => reviewed.push(owner.clone()),
                Said::Not => {}
                Said::Refused => return Ok(Verdict::Refused),
            }
        }
        Ok(Verdict::Stands { reviewed })
    }
}

impl PluginReviewer {
    fn ask(
        &self,
        ed: &Editor,
        port: &Port,
        step: &StepReview,
        effects: &[Effect],
    ) -> Result<Said, Cancelled> {
        let Some((call_id, steps)) = port.begin_review(self.document, &step.name) else {
            return Ok(Said::Not);
        };
        let _ending = Ending(port, call_id);
        let asked = Asked {
            port,
            token: step.token,
            effects,
        };
        self.wait(ed, &asked, &steps)
    }

    fn wait(&self, ed: &Editor, asked: &Asked, steps: &Receiver<Step>) -> Result<Said, Cancelled> {
        let name = &asked.port.name;
        let mut pending = Pending::new(asked.port);
        let begun = Instant::now();
        let mut told = false;
        loop {
            match steps.recv_timeout(LOOK) {
                Ok(step) => {
                    if let Some(said) = asked.serve(ed, step, &mut pending)? {
                        return Ok(said);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    ed.say(about(
                        key!("%{plugin} stopped before it had checked the edit."),
                        name,
                    ));
                    return Ok(Said::Not);
                }
            }
            if ed.is_cancelled() {
                return Err(Cancelled);
            }
            // An answer to a drawing that has moved on would be worthless.
            if !ed.is_latest_step(asked.token)? {
                return Ok(Said::Not);
            }
            if !told && begun.elapsed() >= PATIENCE {
                told = true;
                ed.say(if self.background {
                    about(key!("Waiting for %{plugin} to check the edit."), name)
                } else {
                    about(
                        key!("Waiting for %{plugin} to check the edit. Press Esc to cancel it."),
                        name,
                    )
                });
            }
        }
    }
}

fn about(text: &str, plugin: &str) -> Wording {
    Wording::new(text, &[("plugin", plugin)])
}

/// One plugin being asked about one step.
struct Asked<'a> {
    port: &'a Port,
    token: u64,
    effects: &'a [Effect],
}

impl Asked<'_> {
    /// The plugin is done. It cannot have seen to data a newer version of it
    /// wrote, so the marks stay for that version (those it did see to have
    /// lost theirs with the data it set).
    fn dealt_with(&self) -> Said {
        let newer = |e: &Effect| {
            let kind = e.entry.object_type.as_deref();
            is_newer(&self.port.objects, kind, e.entry.data_version)
        };
        match self.effects.iter().any(newer) {
            true => Said::Not,
            false => Said::Done,
        }
    }

    /// Do what the plugin asks. An answer when that ends the review.
    fn serve(
        &self,
        ed: &Editor,
        step: Step,
        pending: &mut Pending,
    ) -> Result<Option<Said>, Cancelled> {
        let Step { what, reply } = step;
        let name = &self.port.name;
        let (answer, said) = match what {
            What::ReviewPage(offset) => (Ok(page(self.effects, offset, &self.port.objects)), None),
            What::Refuse(message) => {
                let refused = ed.withdraw_step(self.token)?;
                if refused {
                    ed.say(format!("{name}: {message}"));
                }
                let said = if refused { Said::Refused } else { Said::Not };
                (Ok(json!({ "refused": refused })), Some(said))
            }
            What::Finish(Some(error)) => {
                ed.say(format!("{name}: {error}"));
                (Ok(json!({ "applied": false })), Some(Said::Not))
            }
            What::Finish(None) => {
                let held = std::mem::take(pending);
                let to = Into::Reviewed(self.token);
                match commit(ed, to, &self.port.id, held) {
                    Ok(ids) => {
                        let said = self.dealt_with();
                        (Ok(json!({ "applied": true, "ids": ids })), Some(said))
                    }
                    Err(error) => {
                        if error.code != ErrorCode::StaleRevision {
                            ed.say(format!("{name}: {}", error.message));
                        }
                        (Err(error), Some(Said::Not))
                    }
                }
            }
            other => (hold(ed, pending, &self.port.id, other), None),
        };
        let _ = reply.send(answer);
        Ok(said)
    }
}

fn wire(kind: EffectKind) -> &'static str {
    match kind {
        EffectKind::Changed => "changed",
        EffectKind::Erased => "erased",
        EffectKind::Copied => "copied",
        EffectKind::Replaced => "replaced",
        EffectKind::DataChanged => "data_changed",
    }
}

/// One page of what the step did to the objects of a plugin that declares
/// `declared`.
fn page(effects: &[Effect], offset: usize, declared: &[ObjectDecl]) -> Value {
    let id = |id: EntityId| WireId(id.0);
    let mut objects = Vec::new();
    let mut bytes = 0;
    for effect in effects.iter().skip(offset) {
        let entry = &effect.entry;
        let len = size(entry.data.len(), entry.refs.values().map(Vec::len));
        let full = objects.len() >= FIND_PAGE_MAX || bytes + len > FIND_PAGE_BYTES;
        if !objects.is_empty() && full {
            break;
        }
        bytes += len;
        let refs: serde_json::Map<String, Value> = (entry.refs.iter())
            .map(|(name, ids)| {
                let ids = ids.iter().map(|i| json!({ "entity_id": id(*i) })).collect();
                (name.clone(), Value::Array(ids))
            })
            .collect();
        objects.push(json!({
            "effect": wire(effect.kind),
            "entity_id": id(effect.id),
            "from": effect.from.map(id),
            "type": entry.object_type,
            "value": parsed(&entry.data),
            "refs": refs,
            "data_version": entry.data_version,
            "read_only": is_newer(declared, entry.object_type.as_deref(), entry.data_version),
        }));
    }
    let end = offset + objects.len();
    json!({ "objects": objects, "next": (end < effects.len()).then_some(end) })
}

#[cfg(test)]
mod tests {
    use loricad_core::ExtEntry;

    use super::*;

    #[test]
    fn a_large_edit_comes_in_pages_and_none_of_it_is_left_out() {
        let effects: Vec<Effect> = (0..2_500)
            .map(|n| Effect {
                kind: EffectKind::Copied,
                id: EntityId(n),
                from: Some(EntityId(7)),
                entry: ExtEntry::untyped("{}"),
            })
            .collect();
        let (mut offset, mut seen, mut pages) = (Some(0), 0, 0);
        while let Some(at) = offset {
            let page = page(&effects, at, &[]);
            let objects = page["objects"].as_array().unwrap();
            assert_eq!(objects[0]["entity_id"], json!(WireId(seen)));
            seen += objects.len() as u64;
            pages += 1;
            offset = page["next"].as_u64().map(|n| n as usize);
        }
        assert_eq!((seen, pages), (2_500, 3));
        assert_eq!(
            page(&effects[..1], 0, &[])["objects"][0]["effect"],
            "copied"
        );
    }
}
