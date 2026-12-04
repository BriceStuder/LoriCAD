//! AutoCAD's character codes in text: `%%c`, `%%d`, `%%p` and `%%%` stand
//! for Ø, °, ± and %, and `%%u` and `%%o` switch underline and overline on
//! and off. DXF and DWG files keep them as typed; the drawing keeps the
//! characters.

/// `text` with its character codes as the characters (any case: `%%C` is
/// `%%c`). With `markup` (multiline text, whose contents carry format
/// codes), `%%u` and `%%o` become the underline and overline switches
/// `\L`/`\l` and `\O`/`\o`, and a switch left on ends with the text; without
/// it (single-line text and attribute values, whose contents are plain
/// words) they stay as they are, so the file written back keeps them. Any
/// other `%%` is left alone, as is a single `%` or a field `%<…>%`.
pub fn percent_codes(text: &str, markup: bool) -> String {
    replace_codes(text, markup, true)
}

/// Only interpret decoration switches in TEXT that already decoded symbols.
pub(crate) fn percent_decorations(text: &str) -> String {
    replace_codes(text, true, false)
}

fn replace_codes(text: &str, markup: bool, symbols: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut under, mut over) = (false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' || chars.peek() != Some(&'%') {
            out.push(c);
            continue;
        }
        chars.next();
        match chars.peek().map(char::to_ascii_lowercase) {
            Some('c') if symbols => out.push('\u{D8}'),
            Some('d') if symbols => out.push('\u{B0}'),
            Some('p') if symbols => out.push('\u{B1}'),
            Some('%') if symbols => out.push('%'),
            Some('u') if markup => {
                under = !under;
                out.push_str(if under { "\\L" } else { "\\l" });
            }
            Some('o') if markup => {
                over = !over;
                out.push_str(if over { "\\O" } else { "\\o" });
            }
            _ => {
                out.push_str("%%");
                continue;
            }
        }
        chars.next();
    }
    if under {
        out.push_str("\\l");
    }
    if over {
        out.push_str("\\o");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::percent_codes;

    #[test]
    fn the_codes_become_their_characters_in_any_case() {
        assert_eq!(
            percent_codes("45%%d %%c10 %%P1 100%%%", false),
            "45° Ø10 ±1 100%"
        );
        assert_eq!(percent_codes("%%C%%D", true), "Ø°");
    }

    #[test]
    fn underline_and_overline_are_switches_in_multiline_text_only() {
        assert_eq!(percent_codes("%%uab%%u c", true), "\\Lab\\l c");
        assert_eq!(percent_codes("%%oab", true), "\\Oab\\o");
        assert_eq!(percent_codes("%%uab%%u c", false), "%%uab%%u c");
    }

    #[test]
    fn a_single_percent_a_field_and_an_unknown_code_are_left_alone() {
        assert_eq!(percent_codes("50 % off", true), "50 % off");
        assert_eq!(
            percent_codes("%<\\AcVar Date \\f \"M/d/yyyy\">%", true),
            "%<\\AcVar Date \\f \"M/d/yyyy\">%"
        );
        assert_eq!(percent_codes("%%x 5%", true), "%%x 5%");
        assert_eq!(percent_codes("100%%", true), "100%%");
    }
}
