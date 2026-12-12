//! Multileader styles in the library: each kept as a drawing holding it, its
//! text style and its leader linetype, through the shared calls (`shelf.rs`).

use loricad_core::{Attr, Document, MLeaderStyle, MLeaderStyleId, StrokeElement, TextStyle};

use super::{open, NOW};
use crate::library::{MLeaderStyleDef, NameTaken, Stored};

/// A drawing with a multileader style "Repere" that writes in a text style
/// "Plans" (0.8 wide) and leads with a linetype "Tiret" of its own.
fn drawing() -> Document {
    let mut doc = Document::default();
    let text_id = doc.allocate_text_style_id();
    let mut text = TextStyle::new(text_id, "Plans");
    text.width_factor = 0.8;
    doc.push_text_style(text);
    let mut table = doc.linetypes().clone();
    let dash = table
        .add(
            "Tiret",
            "Dashes",
            vec![
                StrokeElement::from_dxf(5.0).unwrap(),
                StrokeElement::from_dxf(-2.0).unwrap(),
            ],
        )
        .unwrap();
    doc.set_linetypes(table);
    let mut style = MLeaderStyle::new(MLeaderStyleId(7), "Repere");
    style.content.text_style = text_id;
    style.leader_linetype = Attr::Set(dash);
    let mut table = doc.mleader_styles().to_vec();
    table.push(style);
    let current = doc.current_mleader_style();
    doc.set_mleader_styles(table, current, 8);
    doc
}

#[test]
fn a_style_reads_back_whole_with_its_text_style_and_linetype() {
    let def = MLeaderStyleDef::from_drawing(&drawing(), "repere", "For leaders").unwrap();
    assert_eq!(def.name(), "Repere");
    let back = MLeaderStyleDef::from_text(&def.to_text(), def.metric()).unwrap();
    assert_eq!(back, def);
    let style = back.drawing().mleader_style_named("Repere").unwrap();
    let text = back.drawing().text_style(style.content.text_style).unwrap();
    assert_eq!(text.name, "Plans");
    assert_eq!(text.width_factor, 0.8);
    let Attr::Set(line) = style.leader_linetype else {
        panic!("the leader linetype should travel with the style");
    };
    assert_eq!(back.drawing().linetypes().get(line).unwrap().name, "Tiret");
    assert_eq!(back.description(), "For leaders");
}

#[test]
fn a_style_is_added_renamed_and_compared_in_the_library() {
    let (_dir, mut lib) = open();
    let def = MLeaderStyleDef::from_drawing(&drawing(), "Repere", "").unwrap();
    let one = std::slice::from_ref(&def);
    let report = lib
        .add_shelved(one, "", true, NameTaken::Cancel, NOW)
        .unwrap();
    assert_eq!(report.added, ["Repere"]);
    let again = lib
        .add_shelved(one, "", true, NameTaken::KeepBoth, NOW)
        .unwrap();
    assert_eq!(again.added, ["Repere_2"]);
    let kept = lib.find_live::<MLeaderStyleDef>("repere_2").unwrap();
    assert!(kept.drawing().mleader_style_named("Repere_2").is_some());
    assert!(kept.same(&def));
    // Only the leader linetype's name counts: loading keeps the drawing's own.
    let mut other = drawing();
    let mut table = other.linetypes().clone();
    let line = table.named("Tiret").unwrap().id;
    let mut record = table.get(line).unwrap().clone();
    record.elements = vec![StrokeElement::from_dxf(9.0).unwrap()];
    table.replace(record).unwrap();
    other.set_linetypes(table);
    let changed = MLeaderStyleDef::from_drawing(&other, "Repere", "").unwrap();
    assert!(changed.same(&def));
}

#[test]
fn a_drawings_own_standard_style_reads_back() {
    // Standard has the first id and is the one the codec insists on.
    let def = MLeaderStyleDef::from_drawing(&Document::default(), "Standard", "").unwrap();
    let back = MLeaderStyleDef::from_text(&def.to_text(), def.metric()).unwrap();
    assert_eq!(back, def);
    assert!(back.drawing().mleader_style_named("Standard").is_some());
}
