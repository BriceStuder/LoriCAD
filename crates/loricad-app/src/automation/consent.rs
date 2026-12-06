//! The question an assistant's file operation puts to the user before it
//! replaces a file, and the user's answer.

use loricad_api::file_ops::OperationState;
use loricad_api::ErrorCode;

use super::file_ops::start;
use crate::state::AppState;

/// What the question to the user says: built only from what the app knows,
/// never from the drawing's text.
pub fn consent_text(state: &AppState) -> Option<(u64, String)> {
    let op = state.automation.file_ops.awaiting()?;
    Some((
        op.id,
        format!(
            "\"{}\" wants to replace this file ({}):\n{}",
            op.client,
            op.kind.name().replace('_', " "),
            op.path.display()
        ),
    ))
}

/// The user's answer to the question `consent_text` asked.
pub fn answer_consent(state: &mut AppState, id: u64, allow: bool) {
    let waiting = state
        .automation
        .file_ops
        .get(id)
        .is_some_and(|o| o.state == OperationState::AwaitingConsent);
    if !waiting {
        return;
    }
    if allow {
        start(state, id);
    } else {
        state.automation.file_ops.fail(
            id,
            ErrorCode::ConsentRequired,
            "The user did not allow replacing that file.",
        );
        state.tell("Declined: the file was not replaced.".to_owned());
    }
}
