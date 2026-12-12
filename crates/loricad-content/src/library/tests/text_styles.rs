//! Text styles in the library: each kept as a drawing holding it, through
//! the shared calls (`shelf.rs`).

use loricad_core::text_style::FontDescriptor;
use loricad_core::{Document, TextStyle};

use super::{open, NOW};
use crate::library::{NameTaken, Stored, TextStyleDef};

/// A drawing with a style "Plans" in Arial, 0.8 wide.
fn drawing() -> Document {
    let mut doc = Document::default();
    let id = doc.allocate_text_style_id();
    let mut style = TextStyle::new(id, "Plans");
    style.font = FontDescriptor::TrueType {
        family: "Arial".into(),
        bold: false,
        italic: true,
    };
    style.width_factor = 0.8;
    doc.push_text_style(style);
    doc
}

#[test]
fn a_style_reads_back_from_its_row_whole() {
    let def = TextStyleDef::from_drawing(&drawing(), "plans", "For plans").unwrap();
    assert_eq!(def.name(), "Plans");
    let back = TextStyleDef::from_text(&def.to_text(), def.metric()).unwrap();
    assert_eq!(back, def);
    let style = back.drawing().text_style_named("Plans").unwrap();
    assert_eq!(style.width_factor, 0.8);
    assert_eq!(back.description(), "For plans");
}

#[test]
fn a_row_whose_drawing_lacks_the_style_does_not_read() {
    let def = TextStyleDef::from_drawing(&drawing(), "Plans", "").unwrap();
    let mut row: serde_json::Value = serde_json::from_str(&def.to_text()).unwrap();
    row["name"] = "Other".into();
    assert!(TextStyleDef::from_text(&row.to_string(), true).is_none());
}

#[test]
fn a_style_is_added_renamed_and_compared_in_the_library() {
    let (_dir, mut lib) = open();
    let def = TextStyleDef::from_drawing(&drawing(), "Plans", "").unwrap();
    let one = std::slice::from_ref(&def);
    let report = lib
        .add_shelved(one, "", true, NameTaken::Cancel, NOW)
        .unwrap();
    assert_eq!(report.added, ["Plans"]);
    let again = lib
        .add_shelved(one, "", true, NameTaken::KeepBoth, NOW)
        .unwrap();
    assert_eq!(again.added, ["Plans_2"]);
    let kept = lib.find_live::<TextStyleDef>("plans_2").unwrap();
    // The drawing inside follows the new name.
    assert!(kept.drawing().text_style_named("Plans_2").is_some());
    assert!(kept.same(&def));
    let bad = TextStyleDef::from_drawing(&drawing(), "Standard", "").unwrap();
    assert!(!bad.same(&def));
}

#[test]
fn a_name_with_a_bar_is_refused() {
    assert!(crate::library::check_style_name("A|B").is_err());
    assert!(crate::library::check_style_name("  ").is_err());
    assert!(crate::library::check_style_name("Standard").is_ok());
}
