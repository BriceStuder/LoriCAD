//! For tests outside this module: an assistant's file operation waiting for
//! the user's consent, so that the question can be drawn.

use std::path::PathBuf;

use loricad_api::file_ops::OperationState;

use super::file_state::{Kind, Plan};
use crate::state::AppState;

/// Put a "wants to replace this file" question up.
pub(crate) fn ask_consent(state: &mut AppState) {
    let id = state.automation.file_ops.add(
        1,
        "test client",
        Kind::SaveAs,
        Plan::SaveAs { uid: 0 },
        PathBuf::from("C:/plans/Ground floor.lcad"),
        None,
    );
    if let Some(op) = state.automation.file_ops.get_mut(id) {
        op.state = OperationState::AwaitingConsent;
    }
}
