//! Reviews: a plugin that asks for them is told what each edit did to the
//! objects carrying its data, and may add to the edit or refuse it. A review
//! is served like a run of a command (it has a `call_id`, and reads, edits
//! and finishes with the same operations), but it may not ask the user
//! anything: the user is waiting for it.

use serde::Deserialize;

/// Hear about edits from now on, or no longer.
pub const REVIEWS: &str = "plugin.reviews";
/// One page of what the edit did.
pub const REVIEW_PAGE: &str = "plugin.review_page";
/// Take the edit back and tell the user why.
pub const REFUSE: &str = "plugin.refuse";

/// Longest message of a refusal, in characters.
pub const REFUSAL_MAX: usize = 300;
/// Most ids one `objects.undone` event carries; past them it says `more`.
pub const UNDONE_IDS_MAX: usize = 1_000;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewsArgs {
    pub on: bool,
}

/// Pages are as large as those of `plugin.find`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewPageArgs {
    pub call_id: u64,
    /// Where the page starts: the `next` of the page before.
    #[serde(default)]
    pub offset: usize,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefuseArgs {
    pub call_id: u64,
    pub message: String,
}
