//! The options a prompt offers.

/// An option offered at a prompt, like `Undo` in `[Undo]`. Typing `key` (or
/// the start of the label) picks it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keyword {
    pub label: String,
    pub key: String,
    /// Tells apart, for translation, two options with the same English label
    /// and different meanings (TEXT's Fit and SPLINE's Fit).
    pub context: Option<&'static str>,
}

impl Keyword {
    pub fn new(label: impl Into<String>, key: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            key: key.into(),
            context: None,
        }
    }
}
