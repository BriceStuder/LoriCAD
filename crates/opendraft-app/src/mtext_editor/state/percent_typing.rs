//! AutoCAD's character codes turned into their characters as they are typed:
//! `%%c`, `%%d`, `%%p` and `%%%` become Ø, °, ± and % the moment the last
//! letter goes in. `%%u` and `%%o` wait for the text to be accepted (see
//! `opendraft_core::text::percent_codes`), as does a code pasted or typed in
//! one go with more after it.

use opendraft_core::text::percent_codes;

use super::MTextEditor;
use crate::mtext_editor::history::Kind;

impl MTextEditor {
    /// A code ending at the caret becomes its character, as a step of its
    /// own, so undo gives the code back as it was typed.
    pub(super) fn typed_code(&mut self, now: f64) {
        let end = self.active.source;
        let Some(from) = end.checked_sub(3) else {
            return;
        };
        let Some(code) = self.working.contents.get(from..end) else {
            return;
        };
        let character = percent_codes(code, false);
        if character != code {
            self.apply(from..end, &character, Kind::Other, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::editor;

    #[test]
    fn a_code_becomes_its_character_as_its_last_letter_is_typed() {
        let mut e = editor("");
        for (i, c) in ["%", "%", "c", "5", "0"].into_iter().enumerate() {
            e.insert(c, i as f64 * 0.1);
        }
        assert_eq!(e.contents(), "\u{D8}50");
        for (typed, shown) in [("%%D", "\u{B0}"), ("%%p", "\u{B1}"), ("%%%", "%")] {
            let mut e = editor("1");
            for c in typed.chars() {
                e.insert(&c.to_string(), 0.0);
            }
            assert_eq!(e.contents(), format!("1{shown}"));
        }
    }

    #[test]
    fn undo_gives_the_typed_code_back() {
        let mut e = editor("");
        for (i, c) in ["a", "%", "%", "c"].into_iter().enumerate() {
            e.insert(c, i as f64 * 0.1);
        }
        assert_eq!(e.contents(), "a\u{D8}");
        assert!(e.undo());
        assert_eq!(e.contents(), "a%%c");
        assert!(e.redo());
        assert_eq!(e.contents(), "a\u{D8}");
    }

    #[test]
    fn underline_a_single_percent_and_other_letters_stay_as_typed() {
        for typed in ["%%u", "50 %", "%%x", "%c"] {
            let mut e = editor("");
            for c in typed.chars() {
                e.insert(&c.to_string(), 0.0);
            }
            assert_eq!(e.contents(), typed);
        }
    }
}
