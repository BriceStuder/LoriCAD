//! Object groups through the native and DXF formats: members, names, the
//! selectable flag and a nested group's parent all come back.

use loricad_core::{Document, Entity, EntityId, ObjectGroup, Point};

fn line(doc: &mut Document, x: f64) -> EntityId {
    doc.add(Entity::Line {
        start: Point::new(x, 0.0),
        end: Point::new(x, 1.0),
    })
}

fn nested() -> Document {
    let mut doc = Document::default();
    let ids: Vec<_> = (0..3).map(|i| line(&mut doc, f64::from(i))).collect();
    let mut inner = ObjectGroup::new("Inner".to_owned(), false);
    inner.entities = vec![ids[1], ids[2]];
    inner.description = "two lines".to_owned();
    let mut outer = ObjectGroup::new("Outer".to_owned(), false);
    outer.entities = vec![ids[0]];
    outer.children = vec!["Inner".to_owned()];
    outer.selectable = false;
    doc.set_groups(vec![inner, outer]);
    doc
}

fn round_trip(extension: &str) -> Document {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join(format!("groups.{extension}"));
    loricad_files::save(&path, &nested()).expect("saves");
    loricad_files::load(&path).expect("loads").document
}

fn check(doc: &Document) {
    assert_eq!(doc.groups().len(), 2);
    let outer = doc.group("Outer").expect("outer group");
    assert_eq!(outer.children, vec!["Inner".to_owned()]);
    assert!(!outer.selectable);
    assert_eq!(doc.group_entities("Outer").len(), 3);
    let inner = doc.group("Inner").expect("inner group");
    assert_eq!(inner.entities.len(), 2);
    assert_eq!(inner.description, "two lines");
}

#[test]
fn a_nested_group_survives_the_native_format() {
    check(&round_trip("lcad"));
}

#[test]
fn a_nested_group_survives_dxf() {
    check(&round_trip("dxf"));
}
