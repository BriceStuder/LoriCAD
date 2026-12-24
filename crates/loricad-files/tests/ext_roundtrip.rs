//! What a plugin keeps on an object or on the drawing comes back from a
//! native file, and a file without any is unchanged (there is no field for
//! it).

use loricad_core::{Document, Entity, ExtEntry, Point};

fn line(doc: &mut Document, x: f64) -> loricad_core::EntityId {
    doc.add(Entity::Line {
        start: Point::new(x, 0.0),
        end: Point::new(x, 1.0),
    })
}

#[test]
fn extension_data_survives_the_native_format_and_only_for_objects_that_remain() {
    let mut doc = Document::default();
    let (a, b) = (line(&mut doc, 0.0), line(&mut doc, 1.0));
    let c = line(&mut doc, 2.0);
    let valve = ExtEntry {
        data: r#"{"part":"A-1"}"#.into(),
        object_type: Some("valve".into()),
        // What refers to an erased object is not saved.
        refs: [("on".into(), vec![c, b]), ("gone".into(), vec![b])].into(),
        data_version: 3,
    };
    doc.set_ext(a, "acme.tags", Some(valve.clone()));
    doc.set_ext(a, "other", Some(ExtEntry::untyped("2")));
    doc.set_ext(b, "acme.tags", Some(ExtEntry::untyped("gone")));
    doc.set_drawing_ext("acme.tags", Some(r#"{"next":4}"#.into()));
    doc.remove(b);
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("ext.lcad");
    loricad_files::save(&path, &doc).expect("saves");
    let back = loricad_files::load(&path).expect("loads").document;
    let expected = ExtEntry {
        refs: [("on".into(), vec![c])].into(),
        ..valve
    };
    assert_eq!(back.ext_entry(a, "acme.tags"), Some(&expected));
    assert_eq!(back.ext_entry(a, "other"), Some(&ExtEntry::untyped("2")));
    assert_eq!(back.drawing_ext("acme.tags"), Some(r#"{"next":4}"#));
    assert_eq!(
        back.ext_entries().len(),
        2,
        "nothing is kept for the removed line"
    );
}

#[test]
fn the_unreviewed_mark_is_saved_for_the_objects_that_have_it() {
    let mut doc = Document::default();
    let (a, b) = (line(&mut doc, 0.0), line(&mut doc, 1.0));
    for id in [a, b] {
        doc.set_ext(id, "acme", Some(ExtEntry::untyped("1")));
    }
    doc.mark_unreviewed(a, "acme");
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("marked.lcad");
    loricad_files::save(&path, &doc).expect("saves");
    let back = loricad_files::load(&path).expect("loads").document;
    assert!(back.is_unreviewed(a, "acme"));
    assert!(!back.is_unreviewed(b, "acme"));
}

#[test]
fn a_drawing_without_extension_data_writes_no_field_for_it() {
    let mut doc = Document::default();
    line(&mut doc, 0.0);
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("plain.lcad");
    loricad_files::save(&path, &doc).expect("saves");
    let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
    assert!(
        !text.contains("\"ext\"") && !text.contains("drawing_ext"),
        "{}",
        &text[..text.len().min(200)]
    );
}

#[test]
fn a_type_that_is_not_a_plain_word_is_dropped_and_the_data_kept() {
    let mut doc = Document::default();
    let a = line(&mut doc, 0.0);
    let odd = ExtEntry {
        data: "1".into(),
        object_type: Some("pid:valve".into()),
        refs: [("two words".into(), vec![a])].into(),
        ..ExtEntry::default()
    };
    doc.set_ext(a, "acme", Some(odd));
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("odd.lcad");
    loricad_files::save(&path, &doc).expect("saves");
    let back = loricad_files::load(&path).expect("loads").document;
    assert_eq!(back.ext_entry(a, "acme"), Some(&ExtEntry::untyped("1")));
}
