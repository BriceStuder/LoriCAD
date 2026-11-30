//! The dialogs translated so far write no English text in their code
//! without `t!` or `key!` (issue #138): a text passed straight to a widget
//! would stay English whatever the language.

use std::path::Path;

/// The dialogs whose texts are all marked; the others follow in later steps.
const MARKED: &[&str] = &[
    "app/consent_dialog",
    "app/file_dialogs",
    "app/linetype_dialog",
    "app/linetype_dialog/load",
    "app/overkill_dialog",
    "app/page_setup_dialog",
    "app/page_setup_dialog/boxes",
    "app/page_setup_dialog/boxes/margins",
    "app/page_setup_dialog/boxes/scale_offset",
    "app/page_setup_dialog/boxes/stored",
    "app/plot_dialog",
    "app/power_select_dialog",
    "app/properties_dialog",
    "app/purge_dialog",
    "app/purge_dialog/purge_tree",
    "app/settings_dialog",
    "app/units_dialog",
    "app/update_notice",
    "colour_ui/select_color",
    "colour_ui/select_color/index_tab",
    "colour_ui/select_color/true_tab",
    "automation/settings_page",
    "content_manager/chrome",
    "content_manager/contents",
    "content_manager/details",
    "content_manager/drawing",
    "content_manager/filter",
    "content_manager/import",
    "content_manager/list",
    "content_manager/mod",
    "content_manager/name_edit",
    "content_manager/tree",
    "content_manager/unit_menu",
    "paper_colour",
    "performance_settings",
    "settings_tracking",
    "settings_ui",
];

/// Calls whose text argument is shown as it is (a text with a word in
/// it; symbols such as "X" or "=" need no translation).
const SHOWN: &[&str] = &[
    ".label(\"",
    ".button(\"",
    ".small_button(\"",
    ".heading(\"",
    ".strong(\"",
    ".small(\"",
    ".on_hover_text(\"",
    ".on_disabled_hover_text(\"",
    "RichText::new(\"",
    "Label::new(\"",
    "Button::new(\"",
    "_button(ui,theme,\"",
    "_button(ui,&self.theme,\"",
    "field_label(ui,theme,\"",
    "group_box(ui,theme,\"",
    "section_header(ui,theme,\"",
    "dialog(ctx,theme,\"",
];

#[test]
fn the_marked_dialogs_show_no_unmarked_text() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut unmarked = Vec::new();
    for name in MARKED {
        let text = std::fs::read_to_string(src.join(format!("{name}.rs"))).unwrap();
        let production = text.split("mod tests {").next().unwrap_or_default();
        for (no, line) in production.lines().enumerate() {
            let squeezed: String = line.split_whitespace().collect();
            let worded = SHOWN.iter().any(|call| {
                squeezed.split(call).skip(1).any(|after| {
                    let text = after.split('"').next().unwrap_or_default();
                    text.as_bytes()
                        .windows(2)
                        .any(|w| w.iter().all(u8::is_ascii_alphabetic))
                })
            });
            if worded {
                unmarked.push(format!("{name}.rs:{}", no + 1));
            }
        }
    }
    assert!(
        unmarked.is_empty(),
        "wrap these texts in t!(..): {unmarked:#?}"
    );
}
