//! A command's name in the right-click menu: "Repeat LIGNE" and the recent
//! commands show the command's French name in French (issue #138, step 7e).

use crate::command_language::shown_name;

/// The menu entry for the command `id` labelled `label`: its label, or in a
/// language that names it ("LIGNE" in French) that name, capitalised as the
/// other entries are ("Ligne").
pub(super) fn shown(id: &str, label: &str, locale: &str) -> String {
    let name = shown_name(id, label, locale);
    if name == label {
        return label.to_owned();
    }
    let mut letters = name.chars();
    match letters.next() {
        Some(first) => first
            .to_uppercase()
            .chain(letters.flat_map(char::to_lowercase))
            .collect(),
        None => String::new(),
    }
}

/// "Repeat LINE" in `locale`, for the last command named `name`.
pub(super) fn repeat(name: &str, locale: &str) -> String {
    rust_i18n::t!(
        "Repeat %{command}",
        command = name.to_uppercase(),
        locale = locale
    )
    .into_owned()
}

#[cfg(test)]
mod tests {
    use super::{repeat, shown};

    #[test]
    fn english_keeps_the_labels() {
        assert_eq!(shown("draw.line", "Line", "en"), "Line");
        assert_eq!(repeat("Line", "en"), "Repeat LINE");
    }

    #[test]
    fn french_names_the_command_in_french() {
        assert_eq!(shown("draw.line", "Line", "fr"), "Ligne");
        assert_eq!(shown("modify.move", "Move", "fr"), "Deplacer");
        assert_eq!(
            repeat(&shown("draw.line", "Line", "fr"), "fr"),
            "Répéter LIGNE"
        );
    }

    #[test]
    fn a_command_without_a_french_name_keeps_its_label() {
        assert_eq!(shown("no.such.command", "Whatever", "fr"), "Whatever");
    }
}
