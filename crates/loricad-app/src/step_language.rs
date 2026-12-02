//! The names of undo steps in the language of the interface (issue #138,
//! step 7e). A step is named in English where it is recorded, as outside
//! callers read it; "Undo: Move" shows it translated, under the context
//! `step` so that "Copy" the step and "Copy" the command can differ.

use loricad_commands::Wording;

/// Steps named after a block or a layer, which keep that name as it is.
const WITH_NAME: [&str; 2] = ["New layer ", "Save block "];

/// The wording of the step `name`: translated when it is a known step, else
/// shown as it is.
pub fn step(name: &str) -> Wording {
    for prefix in WITH_NAME {
        if let Some(rest) = name.strip_prefix(prefix) {
            let mut wording = Wording::in_context("step", format!("{prefix}%{{name}}"));
            wording.values.push(("name".to_owned(), rest.to_owned()));
            return wording;
        }
    }
    Wording::in_context("step", name)
}

#[cfg(test)]
mod tests {
    use super::step;
    use std::borrow::Cow;

    fn french(name: &str) -> String {
        step(name).shown(&|text| Cow::Owned(rust_i18n::t!(text, locale = "fr").into_owned()))
    }

    #[test]
    fn a_known_step_is_translated_and_an_unknown_one_is_not() {
        assert_eq!(french("Move"), "Déplacer");
        assert_eq!(french("Copy"), "Copie");
        assert_eq!(french("Not a step"), "Not a step");
    }

    #[test]
    fn a_step_named_after_a_layer_or_block_keeps_its_name() {
        assert_eq!(french("New layer Murs"), "Nouveau calque Murs");
        assert_eq!(french("Save block Porte"), "Enregistrement du bloc Porte");
    }

    #[test]
    fn in_english_the_step_reads_as_it_was_named() {
        let english = step("New layer Murs").english();
        assert_eq!(english, "New layer Murs");
        assert_eq!(step("Move").english(), "Move");
    }
}
