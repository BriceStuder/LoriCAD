//! Dimension styles in the library: each kept as a drawing holding it and its
//! text style, through the shared calls (`shelf.rs`).

use loricad_core::{DimStyle, Document, TextStyle};

use super::{open, NOW};
use crate::library::{DimStyleDef, NameTaken, Stored};

/// A drawing with a dimension style "Cotes" writing in a text style "Plans"
/// (0.8 wide).
fn drawing() -> Document {
    let mut doc = Document::default();
    let id = doc.allocate_text_style_id();
    let mut text = TextStyle::new(id, "Plans");
    text.width_factor = 0.8;
    doc.push_text_style(text);
    let mut style = DimStyle {
        name: "Cotes".into(),
        ..DimStyle::default()
    };
    style.text_style = id;
    doc.set_dim_style(style);
    doc
}

#[test]
fn a_style_reads_back_from_its_row_whole_with_its_text_style() {
    let def = DimStyleDef::from_drawing(&drawing(), "cotes", "For cotes").unwrap();
    assert_eq!(def.name(), "Cotes");
    let back = DimStyleDef::from_text(&def.to_text(), def.metric()).unwrap();
    assert_eq!(back, def);
    let style = back.drawing().dim_style_named("Cotes").unwrap();
    let text = back.drawing().text_style(style.text_style).unwrap();
    assert_eq!(text.name, "Plans");
    assert_eq!(text.width_factor, 0.8);
    assert_eq!(back.description(), "For cotes");
}

#[test]
fn a_row_whose_drawing_lacks_the_style_does_not_read() {
    let def = DimStyleDef::from_drawing(&drawing(), "Cotes", "").unwrap();
    let mut row: serde_json::Value = serde_json::from_str(&def.to_text()).unwrap();
    row["name"] = "Other".into();
    assert!(DimStyleDef::from_text(&row.to_string(), true).is_none());
}

#[test]
fn a_style_is_added_renamed_and_compared_in_the_library() {
    let (_dir, mut lib) = open();
    let def = DimStyleDef::from_drawing(&drawing(), "Cotes", "").unwrap();
    let one = std::slice::from_ref(&def);
    let report = lib
        .add_shelved(one, "", true, NameTaken::Cancel, NOW)
        .unwrap();
    assert_eq!(report.added, ["Cotes"]);
    let again = lib
        .add_shelved(one, "", true, NameTaken::KeepBoth, NOW)
        .unwrap();
    assert_eq!(again.added, ["Cotes_2"]);
    let kept = lib.find_live::<DimStyleDef>("cotes_2").unwrap();
    // The drawing inside follows the new name.
    assert!(kept.drawing().dim_style_named("Cotes_2").is_some());
    assert!(kept.same(&def));
    // Only the text style's name counts: loading keeps the drawing's own.
    let mut other = drawing();
    let mut style = other.dim_style_named("Cotes").unwrap().clone();
    let plans = other.text_style_named("Plans").unwrap().clone();
    let mut wide = plans.clone();
    wide.width_factor = 1.0;
    other.replace_text_style(wide);
    style.name = "Cotes".into();
    other.set_dim_style(style);
    let changed = DimStyleDef::from_drawing(&other, "Cotes", "").unwrap();
    assert!(changed.same(&def));
}
