//! Wording helpers shared by every crate.

use std::fmt;

/// "1 object", "3 objects": a count and a regular noun, for text that is not
/// translated (warnings, notes, tool results). Text the user reads in the
/// interface counts with `Wording::count` instead.
pub fn plural(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

/// The error of the checks that say why a piece of drawing data is not valid
/// (a block definition, a field, the drawing's properties, an external
/// reference). It carries the sentence the user reads, so the wording stays
/// where the check is, and a caller can tell a refusal from a failure by its
/// type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationError(String);

impl ValidationError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }

    /// The sentence, as the check wrote it.
    pub fn message(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ValidationError {}

impl From<String> for ValidationError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<&str> for ValidationError {
    fn from(message: &str) -> Self {
        Self(message.to_owned())
    }
}

impl From<ValidationError> for String {
    fn from(error: ValidationError) -> Self {
        error.0
    }
}

#[cfg(test)]
mod tests {
    use super::{plural, ValidationError};

    #[test]
    fn plural_adds_s_except_for_one() {
        assert_eq!(plural(0, "object"), "0 objects");
        assert_eq!(plural(1, "object"), "1 object");
        assert_eq!(plural(2, "object"), "2 objects");
    }

    #[test]
    fn a_validation_error_shows_the_text_it_was_given() {
        let e: ValidationError = "Name is empty".into();
        assert_eq!(e.to_string(), "Name is empty");
        assert_eq!(e.message(), "Name is empty");
        assert_eq!(String::from(e), "Name is empty");
    }
}
