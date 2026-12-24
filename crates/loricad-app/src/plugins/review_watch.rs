//! Reviews of edits no command made: the Properties panel's, a grip dragged
//! without a command, an automation client's. Each frame looks for them and
//! has the plugins asked on a thread of its own, so the user goes on working.
//! An edit made meanwhile overtakes the review: the objects then keep the
//! unreviewed mark, for the plugin to see to later.

use std::sync::Arc;

use loricad_api::ids::WireId;
use loricad_api::plugin_review_ops::UNDONE_IDS_MAX;
use loricad_commands::{Context, Editor, Reviewer, Runner, StepReview, Verdict};
use serde_json::json;

use super::review::{whom, Ask, PluginReviewer};
use super::Hub;
use crate::state::AppState;

/// A review under way: the drawing's uid, and the thread that waits.
pub(crate) struct Reviewing {
    document: u64,
    runner: Runner,
}

impl AppState {
    /// Look for edits to review, and move on the reviews under way. Called
    /// every frame.
    pub(crate) fn poll_reviews(&mut self) {
        let hub = Arc::clone(&self.automation.plugin_hub);
        for doc in &mut self.docs {
            // The Block Editor has its own drawing in the session meanwhile.
            if doc.placeholder || doc.block_edit.is_some() {
                continue;
            }
            for (plugin, ids) in doc.session.take_undone() {
                tell_undone(&hub, &plugin, doc.uid, ids.into_iter().map(|id| id.0));
            }
            let mut steps = doc.session.take_unreviewed_steps();
            let last = steps.pop();
            // An edit with another already on top of it is past amending.
            for step in steps {
                let settled = settled(&hub, &step);
                doc.session.end_review(step.token, &settled);
            }
            let Some(step) = last else { continue };
            let asks = |owner: &String| matches!(whom(&hub, owner, step.made_by), Ask::Port(_));
            if step.effects.keys().any(asks) {
                let runner = start(&hub, doc.uid, step, self.io.command_waker());
                let document = doc.uid;
                let reviews = &mut self.automation.plugin_reviews;
                reviews.push(Reviewing { document, runner });
            } else {
                let settled = settled(&hub, &step);
                doc.session.end_review(step.token, &settled);
            }
        }
        self.pump_reviews();
    }

    fn pump_reviews(&mut self) {
        let mut reviews = std::mem::take(&mut self.automation.plugin_reviews);
        reviews.retain_mut(|review| {
            let Some(doc) = self.docs.iter_mut().find(|d| d.uid == review.document) else {
                return false;
            };
            if doc.block_edit.is_some() {
                return true;
            }
            review.runner.poll_briskly(&mut doc.session);
            doc.prune_selection();
            for said in review.runner.take_said() {
                self.cmdline.say(said);
            }
            review.runner.is_active()
        });
        self.automation.plugin_reviews = reviews;
    }
}

/// The plugins that need not be asked about `step`, and are not absent.
fn settled(hub: &Hub, step: &StepReview) -> Vec<String> {
    let owners = step.effects.keys();
    owners
        .filter(|owner| matches!(whom(hub, owner, step.made_by), Ask::NoNeed))
        .cloned()
        .collect()
}

fn start(
    hub: &Arc<Hub>,
    document: u64,
    step: StepReview,
    waker: loricad_commands::Waker,
) -> Runner {
    let reviewer = PluginReviewer {
        hub: Arc::clone(hub),
        document,
        background: true,
    };
    let context = Context::default().with(Arc::new(waker));
    Runner::start_with("review", Vec::new(), context, move |ed: &mut Editor| {
        let token = step.token;
        match reviewer.review(ed, step)? {
            Verdict::Stands { reviewed } => ed.end_review(token, reviewed),
            Verdict::Refused => Ok(()),
        }
    })
}

/// Tell `plugin` that undo or redo touched its objects `ids`.
fn tell_undone(hub: &Hub, plugin: &str, document: u64, ids: impl Iterator<Item = u64>) {
    let Some(port) = hub.port(plugin) else {
        return;
    };
    let mut ids: Vec<WireId> = ids.take(UNDONE_IDS_MAX + 1).map(WireId).collect();
    let more = ids.len() > UNDONE_IDS_MAX;
    ids.truncate(UNDONE_IDS_MAX);
    let document_id = crate::automation::document_id(&port.instance, document);
    port.publish(
        "objects.undone",
        &json!({ "document_id": document_id, "ids": ids, "more": more }),
    );
}
