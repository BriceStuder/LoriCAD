//! The search of Power Select, without its dialog.

use std::collections::BTreeSet;

use loricad_core::{Entity, EntityKind, Point};

use super::*;

fn circle(r: f64) -> Entity {
    Entity::Circle {
        center: Point::new(0.0, 0.0),
        radius: r,
    }
}

fn line() -> Entity {
    Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(1.0, 0.0),
    }
}

/// Circles of diameter 2, 6 and 12, and a line.
fn drawing() -> (Document, Vec<EntityId>) {
    let mut doc = Document::default();
    let ids = [circle(1.0), circle(3.0), circle(6.0), line()]
        .into_iter()
        .map(|e| doc.add(e))
        .collect();
    (doc, ids)
}

fn draft(operator: Operator, value: &str) -> Draft {
    Draft {
        kind: Some(EntityKind::Circle.into()),
        prop: Prop::Field(Field::Diameter),
        operator,
        value: value.to_owned(),
        ..Draft::default()
    }
}

/// Nothing a plugin declares, and `selection` selected.
fn within<T>(doc: &Document, selection: &BTreeSet<EntityId>, what: impl Fn(&Search) -> T) -> T {
    what(&Search {
        document: doc,
        catalogue: &Catalogue::default(),
        selection,
    })
}

fn found(doc: &Document, d: &Draft) -> Vec<EntityId> {
    within(doc, &BTreeSet::new(), |s| s.run(doc.units(), d))
}

#[test]
fn equals_finds_the_circle_of_that_diameter() {
    let (doc, ids) = drawing();
    assert_eq!(found(&doc, &draft(Operator::Equals, "6.00")), [ids[1]]);
}

#[test]
fn greater_and_less_than_compare_numbers_and_stay_in_the_kind() {
    let (doc, ids) = drawing();
    assert_eq!(
        found(&doc, &draft(Operator::Greater, "2")),
        [ids[1], ids[2]]
    );
    assert_eq!(found(&doc, &draft(Operator::Less, "12")), [ids[0], ids[1]]);
    assert_eq!(
        found(&doc, &draft(Operator::All, "")),
        [ids[0], ids[1], ids[2]]
    );
}

#[test]
fn exclude_takes_everything_else_in_scope() {
    let (doc, ids) = drawing();
    let mut d = draft(Operator::Equals, "6");
    d.include = false;
    assert_eq!(found(&doc, &d), [ids[0], ids[2], ids[3]]);
}

#[test]
fn the_current_selection_limits_the_search() {
    let (doc, ids) = drawing();
    let selection: BTreeSet<_> = [ids[1], ids[3]].into();
    let mut d = draft(Operator::All, "");
    d.scope = Scope::Selection;
    assert_eq!(
        within(&doc, &selection, |s| s.run(doc.units(), &d)),
        [ids[1]]
    );
    d.kind = None;
    assert_eq!(
        within(&doc, &selection, |s| s.run(doc.units(), &d)),
        [ids[1], ids[3]]
    );
}

fn matches(pattern: &str, text: &str) -> bool {
    wildcard_match(pattern, text)
}

#[test]
fn wildcard_follows_star_and_question_mark_rules() {
    assert!(matches("", ""));
    assert!(!matches("", "a"));
    assert!(matches("*", ""));
    assert!(matches("**", "abc"));
    assert!(matches("A*C", "abc"));
    assert!(matches("a*b*c", "aXXbYYc"));
    assert!(!matches("a*b*c", "aXXbYY"));
    assert!(matches("a?c", "ABC"));
    assert!(!matches("a?c", "ac"));
    assert!(matches("*b", "abb"));
    assert!(!matches("a", "ab"));
    assert!(matches("a*", "a"));
}

#[test]
fn wildcard_does_not_blow_up_on_repeated_stars() {
    let text = "a".repeat(5_000);
    assert!(!matches(&format!("{}b", "*a".repeat(30)), &text));
    assert!(matches(&format!("{}a", "*a".repeat(30)), &text));
}

#[test]
fn layers_match_by_name_and_by_wildcard() {
    let mut doc = Document::default();
    let a = doc.allocate_layer_id();
    doc.push_layer(loricad_core::Layer::new(a, "Walls-Ext"));
    let on_walls = doc.add_with(circle(1.0), loricad_core::Attributes::on_layer(a));
    doc.add(circle(2.0));
    let mut d = Draft {
        prop: Prop::Layer,
        value: "walls-ext".to_owned(),
        ..Draft::default()
    };
    assert_eq!(found(&doc, &d), [on_walls]);
    d.operator = Operator::Wildcard;
    d.value = "wall*".to_owned();
    assert_eq!(found(&doc, &d), [on_walls]);
    d.value = "w?lls-e??".to_owned();
    assert_eq!(found(&doc, &d), [on_walls]);
}

#[test]
fn the_dialog_offers_what_the_drawing_has() {
    let (doc, _) = drawing();
    let none = BTreeSet::new();
    assert_eq!(
        within(&doc, &none, |s| s.kinds_in(Scope::Drawing)),
        [EntityKind::Circle.into(), EntityKind::Line.into()]
    );
    let props = within(&doc, &none, |s| {
        s.props_for(Scope::Drawing, Some(EntityKind::Circle.into()))
    });
    assert!(props.iter().any(|(_, l)| l == "Diameter"));
    let any = within(&doc, &none, |s| s.props_for(Scope::Drawing, None));
    assert!(!any.iter().any(|(_, l)| l == "Diameter"));
    let d = draft(Operator::Equals, "");
    assert_eq!(
        within(&doc, &none, |s| s.values_present(doc.units(), &d)),
        ["2.0000", "6.0000", "12.0000"]
    );
}

#[test]
fn a_value_that_is_not_a_number_is_not_usable() {
    let (doc, _) = drawing();
    assert!(value_is_usable(doc.units(), &draft(Operator::Equals, "6")));
    assert!(!value_is_usable(
        doc.units(),
        &draft(Operator::Equals, "six")
    ));
    assert!(value_is_usable(doc.units(), &draft(Operator::All, "")));
}
