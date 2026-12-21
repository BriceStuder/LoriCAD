//! Multiline attributes (AutoCAD's "Multiple lines" mode): the value is
//! multiline-text contents, so it holds paragraph breaks and any formatting
//! a file brought, and it wraps at the box's width.
//!
//! The forms edit such a value as plain lines (a line break for each
//! paragraph). A value left as it reads keeps its contents, formatting
//! included; one typed anew is plain text again.

use super::field::{FieldRun, FieldText};
use super::field_edit;
use crate::text::{escape_for_contents, parse_with, TextLimits};

/// The box of a multiline attribute.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AttributeLines {
    /// Where lines wrap (AutoCAD's boundary width); 0 turns wrapping off.
    pub width: f64,
}

impl AttributeLines {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.width.is_finite() && self.width >= 0.0 {
            Ok(())
        } else {
            Err("the boundary width must be zero or above")
        }
    }

    /// The box `factor` times as large.
    pub fn scaled(self, factor: f64) -> Self {
        Self {
            width: self.width * factor.abs(),
        }
    }
}

/// Contents as they read: paragraph breaks as newlines, formatting dropped.
/// Contents that do not parse are shown as they are.
pub fn plain_lines(contents: &str) -> String {
    match parse_with(contents, TextLimits::default()) {
        Ok(parsed) => parsed.plain_text(contents),
        Err(_) => contents.to_owned(),
    }
}

/// The value as the forms edit it: each run of text as it reads, each field
/// one unit.
pub fn plain_runs(value: &FieldText) -> Vec<FieldRun> {
    field_edit::runs_of(value)
        .into_iter()
        .map(|run| match run {
            FieldRun::Literal(s) => FieldRun::Literal(plain_lines(&s)),
            field => field,
        })
        .collect()
}

/// The value typed in the forms as `runs` of plain text.
pub fn contents_of(runs: &[FieldRun]) -> FieldText {
    let escaped: Vec<FieldRun> = runs
        .iter()
        .map(|run| match run {
            FieldRun::Literal(s) => FieldRun::Literal(escape_for_contents(s)),
            field => field.clone(),
        })
        .collect();
    field_edit::text_of(&escaped)
}

/// What a value typed at the command line means: `\P` starts a new line,
/// as in AutoCAD's multiline text.
pub fn typed_lines(typed: &str) -> String {
    typed.replace("\\P", "\n")
}

/// A value typed at the command line: as it is on one line; for a
/// multiline attribute, its `\P` new lines made contents.
pub fn typed_value(typed: &str, multiline: bool) -> FieldText {
    if multiline {
        contents_of(&[FieldRun::Literal(typed_lines(typed))])
    } else {
        FieldText::Literal(typed.to_owned())
    }
}

/// `value` as the command line shows it: a multiline one as it reads, a
/// `\P` for each new line.
pub fn prompt_value(value: &FieldText, multiline: bool) -> String {
    if multiline {
        plain_lines(&shown_contents(value)).replace('\n', "\\P")
    } else {
        value.display()
    }
}

/// Multiline contents with every field shown by its value, the value
/// escaped so it reads as typed.
pub fn shown_contents(value: &FieldText) -> String {
    match value {
        FieldText::Literal(s) => s.clone(),
        FieldText::Runs(runs) => runs
            .iter()
            .map(|r| match r {
                FieldRun::Literal(s) => s.clone(),
                FieldRun::Field(f) => escape_for_contents(&f.display()),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraphs_read_as_lines_and_formatting_is_dropped() {
        assert_eq!(plain_lines("one\\Ptwo"), "one\ntwo");
        assert_eq!(plain_lines("{\\fArial|b1;bold} word"), "bold word");
        assert_eq!(plain_lines("a \\{b\\}"), "a {b}");
    }

    #[test]
    fn lines_typed_in_a_form_become_contents() {
        let runs = [FieldRun::Literal("one\ntwo {x}".into())];
        assert_eq!(
            contents_of(&runs),
            FieldText::Literal("one\\Ptwo \\{x\\}".into())
        );
    }

    #[test]
    fn a_value_left_as_it_reads_round_trips_to_the_same_lines() {
        let value = FieldText::Literal("{\\fArial|b1;A}\\PB".into());
        let runs = plain_runs(&value);
        assert_eq!(runs, vec![FieldRun::Literal("A\nB".into())]);
    }

    #[test]
    fn backslash_p_typed_at_the_command_line_is_a_new_line() {
        assert_eq!(typed_lines("Room\\P12"), "Room\n12");
        assert_eq!(typed_lines("no break"), "no break");
    }

    #[test]
    fn the_command_line_shows_and_takes_new_lines_as_backslash_p() {
        let value = typed_value("A\\P{B}", true);
        assert_eq!(value, FieldText::Literal("A\\P\\{B\\}".into()));
        assert_eq!(prompt_value(&value, true), "A\\P{B}");
        assert_eq!(
            typed_value("A\\P", false),
            FieldText::Literal("A\\P".into())
        );
    }

    #[test]
    fn a_box_scales_and_refuses_a_negative_width() {
        let lines = AttributeLines { width: 10.0 };
        assert_eq!(lines.scaled(-2.0).width, 20.0);
        assert!(AttributeLines { width: -1.0 }.validate().is_err());
        assert!(AttributeLines { width: 0.0 }.validate().is_ok());
    }
}
