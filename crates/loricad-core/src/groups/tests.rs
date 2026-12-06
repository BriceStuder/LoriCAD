use std::collections::HashMap;

use super::*;
use crate::{Entity, Point};

fn line(doc: &mut Document, x: f64) -> EntityId {
    doc.add(Entity::Line {
        start: Point::new(x, 0.0),
        end: Point::new(x, 1.0),
    })
}

fn group(name: &str, entities: &[EntityId], children: &[&str]) -> ObjectGroup {
    let mut g = ObjectGroup::new(name.to_owned(), false);
    g.entities = entities.to_vec();
    g.children = children.iter().map(|c| (*c).to_owned()).collect();
    g
}

fn sorted(mut ids: Vec<EntityId>) -> Vec<EntityId> {
    ids.sort_by_key(|id| format!("{id:?}"));
    ids
}

#[test]
fn set_groups_drops_duplicates_self_references_and_missing_members() {
    let mut doc = Document::default();
    let (a, b) = (line(&mut doc, 0.0), line(&mut doc, 1.0));
    let gone = line(&mut doc, 2.0);
    doc.remove_many(&[gone]);
    doc.set_groups(vec![
        group("One", &[a, a, gone], &["one", "Missing"]),
        group("ONE", &[b], &[]),
        group("Empty", &[gone], &[]),
    ]);
    assert_eq!(doc.groups().len(), 1);
    let one = doc.group("one").unwrap();
    assert_eq!(one.entities, vec![a]);
    assert!(one.children.is_empty());
}

#[test]
fn set_groups_breaks_a_cycle_without_losing_the_members() {
    let mut doc = Document::default();
    let (a, b) = (line(&mut doc, 0.0), line(&mut doc, 1.0));
    doc.set_groups(vec![group("A", &[a], &["B"]), group("B", &[b], &["A"])]);
    assert!(doc.group_entities("A").contains(&a));
    assert!(doc.group_entities("B").contains(&b));
}

#[test]
fn set_groups_returns_the_table_it_replaced() {
    let mut doc = Document::default();
    let a = line(&mut doc, 0.0);
    assert!(doc.set_groups(vec![group("A", &[a], &[])]).is_empty());
    let old = doc.set_groups(Vec::new());
    assert_eq!(old.len(), 1);
    assert!(doc.groups().is_empty());
}

#[test]
fn picking_one_member_selects_the_whole_group_and_its_children() {
    let mut doc = Document::default();
    let ids: Vec<_> = (0..4).map(|i| line(&mut doc, f64::from(i))).collect();
    doc.set_groups(vec![
        group("Inner", &[ids[1], ids[2]], &[]),
        group("Outer", &[ids[0]], &["Inner"]),
    ]);
    let picked = doc.expand_group_selection(vec![ids[2]]);
    assert_eq!(sorted(picked), sorted(vec![ids[0], ids[1], ids[2]]));
    let loose = doc.expand_group_selection(vec![ids[3]]);
    assert_eq!(loose, vec![ids[3]]);
}

#[test]
fn a_group_that_is_not_selectable_does_not_expand() {
    let mut doc = Document::default();
    let (a, b) = (line(&mut doc, 0.0), line(&mut doc, 1.0));
    let mut g = group("G", &[a, b], &[]);
    g.selectable = false;
    doc.set_groups(vec![g]);
    assert_eq!(doc.expand_group_selection(vec![a]), vec![a]);
}

#[test]
fn overlapping_groups_both_join_the_selection() {
    let mut doc = Document::default();
    let ids: Vec<_> = (0..3).map(|i| line(&mut doc, f64::from(i))).collect();
    doc.set_groups(vec![
        group("L", &[ids[0], ids[1]], &[]),
        group("R", &[ids[1], ids[2]], &[]),
    ]);
    let picked = doc.expand_group_selection(vec![ids[1]]);
    assert_eq!(sorted(picked), sorted(ids));
}

#[test]
fn grouping_selected_groups_makes_them_children_of_the_new_one() {
    let mut doc = Document::default();
    let ids: Vec<_> = (0..3).map(|i| line(&mut doc, f64::from(i))).collect();
    doc.set_groups(vec![
        group("Inner", &[ids[0], ids[1]], &[]),
        group("Partial", &[ids[1], ids[2]], &[]),
    ]);
    let whole = doc.whole_groups(&[ids[0], ids[1]]);
    assert_eq!(whole.len(), 1);
    assert_eq!(whole[0].name, "Inner");
}

#[test]
fn erasing_a_member_prunes_the_group_and_hands_back_the_old_table() {
    let mut doc = Document::default();
    let (a, b) = (line(&mut doc, 0.0), line(&mut doc, 1.0));
    doc.set_groups(vec![group("G", &[a, b], &[])]);
    let other = line(&mut doc, 9.0);
    assert!(doc.prune_groups(&[other]).is_none());
    doc.remove_many(&[a, b]);
    let old = doc.prune_groups(&[a, b]).unwrap();
    assert_eq!(old[0].entities, vec![a, b]);
    assert!(doc.groups().is_empty());
}

#[test]
fn remapping_keeps_complete_groups_only_and_renames_clashes() {
    let mut doc = Document::default();
    let ids: Vec<_> = (0..3).map(|i| line(&mut doc, f64::from(i))).collect();
    doc.set_groups(vec![
        group("Inner", &[ids[0]], &[]),
        group("Outer", &[ids[1]], &["Inner"]),
        group("Partial", &[ids[1], ids[2]], &[]),
    ]);
    let mut copy = Document::default();
    let new: Vec<_> = (0..2).map(|i| line(&mut copy, f64::from(i))).collect();
    let map: HashMap<_, _> = ids.iter().copied().zip(new.iter().copied()).collect();
    copy.set_groups(vec![group("Inner", &[new[0]], &[])]);
    let copies = doc.remap_groups(&map, &copy);
    let names: Vec<_> = copies.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names.len(), 2);
    assert!(!names.contains(&"Partial"));
    let renamed = copies.iter().find(|g| g.entities == vec![new[0]]).unwrap();
    assert!(renamed.unnamed && renamed.name.starts_with("*A"));
    let outer = copies.iter().find(|g| g.name == "Outer").unwrap();
    assert_eq!(outer.children, vec![renamed.name.clone()]);
}
