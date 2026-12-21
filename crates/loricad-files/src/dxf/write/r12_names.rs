//! Names R12 allows for a table entry: up to 31 letters, digits, `$`, `-` and
//! `_`. AutoCAD refuses the whole file for any other ("Improper table entry
//! name"), so such names are changed: "Cloisons légères" is written
//! `Cloisons_legeres`.

use std::borrow::Cow;
use std::collections::HashSet;

use loricad_core::Document;

const LONGEST: usize = 31;

fn is_allowed_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '$' | '-' | '_')
}

fn is_allowed(name: &str) -> bool {
    (1..=LONGEST).contains(&name.len()) && name.chars().all(is_allowed_char)
}

/// `name` in the characters R12 allows: accents dropped, others as `_`.
fn plain(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        match c {
            c if is_allowed_char(c) => out.push(c),
            'À'..='Å' => out.push('A'),
            'Æ' => out.push_str("AE"),
            'Ç' => out.push('C'),
            'È'..='Ë' => out.push('E'),
            'Ì'..='Ï' => out.push('I'),
            'Ñ' => out.push('N'),
            'Ò'..='Ö' | 'Ø' => out.push('O'),
            'Œ' => out.push_str("OE"),
            'Ù'..='Ü' => out.push('U'),
            'à'..='å' => out.push('a'),
            'æ' => out.push_str("ae"),
            'ç' => out.push('c'),
            'è'..='ë' => out.push('e'),
            'ì'..='ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ò'..='ö' | 'ø' => out.push('o'),
            'œ' => out.push_str("oe"),
            'ß' => out.push_str("ss"),
            'ù'..='ü' => out.push('u'),
            'ÿ' => out.push('y'),
            _ => out.push('_'),
        }
    }
    if out.is_empty() {
        out.push('_');
    }
    out.truncate(LONGEST);
    out
}

/// The new name of each of `names` that R12 does not allow (`None`: kept).
/// No two end up the same, whatever their case.
fn changes(names: &[&str]) -> Vec<Option<String>> {
    let kept = names.iter().filter(|n| is_allowed(n));
    let mut taken: HashSet<String> = kept.map(|n| n.to_uppercase()).collect();
    let mut change = |name: &str| {
        let base = plain(name);
        let mut new = base.clone();
        let mut n = 2;
        while !taken.insert(new.to_uppercase()) {
            let end = format!("_{n}");
            new = format!("{}{end}", &base[..base.len().min(LONGEST - end.len())]);
            n += 1;
        }
        new
    };
    names
        .iter()
        .map(|name| (!is_allowed(name)).then(|| change(name)))
        .collect()
}

/// `document` with every layer, linetype and saved coordinate system under a
/// name R12 allows, and how many had to change.
pub(super) fn allowed(document: &Document) -> (Cow<'_, Document>, usize) {
    let records = document.linetypes().records();
    let saved = document.named_ccs();
    let layers: Vec<&str> = document.layers().iter().map(|l| l.name.as_str()).collect();
    let linetypes: Vec<&str> = records.iter().map(|r| r.name.as_str()).collect();
    let systems: Vec<&str> = saved.iter().map(|n| n.name.as_str()).collect();
    let (layers, linetypes, systems) = (changes(&layers), changes(&linetypes), changes(&systems));
    let all = layers.iter().chain(&linetypes).chain(&systems);
    let changed = all.filter(|name| name.is_some()).count();
    if changed == 0 {
        return (Cow::Borrowed(document), 0);
    }
    let mut copy = document.clone();
    for (layer, name) in document.layers().iter().zip(layers) {
        if let Some(name) = name {
            let mut layer = layer.clone();
            layer.name = name;
            copy.replace_layer(layer);
        }
    }
    let mut table = document.linetypes().clone();
    for (record, name) in records.iter().zip(linetypes) {
        if let Some(name) = name {
            let mut record = record.clone();
            record.name = name;
            // Only a special record is refused, and their names are allowed.
            let _ = table.replace(record);
        }
    }
    copy.set_linetypes(table);
    let mut named = saved.to_vec();
    for (system, name) in named.iter_mut().zip(systems) {
        if let Some(name) = name {
            system.name = name;
        }
    }
    copy.set_named_ccs(named);
    (Cow::Owned(copy), changed)
}

#[cfg(test)]
mod tests {
    use loricad_core::{Attributes, Entity, Layer, Point};

    use super::*;
    use crate::dxf::{read::read, write::write_r12};

    #[test]
    fn names_are_changed_only_when_r12_refuses_them_and_stay_apart() {
        let long = "A layer name that is longer than R12 allows";
        let names = [
            "Walls",
            "a b",
            "a_b",
            "Cloisons légères",
            "",
            long,
            "A-B$1",
            "Ω",
        ];
        let new = changes(&names);
        let new: Vec<Option<&str>> = new.iter().map(Option::as_deref).collect();
        assert_eq!(
            new,
            [
                None,
                Some("a_b_2"),
                None,
                Some("Cloisons_legeres"),
                Some("_"),
                Some("A_layer_name_that_is_longer_tha"),
                None,
                Some("__2"),
            ]
        );
        assert!(new.iter().flatten().all(|name| is_allowed(name)));
        let twins = changes(&[&format!("{long} 1"), &format!("{long} 2")]);
        assert_ne!(twins[0], twins[1]);
        assert!(twins.iter().flatten().all(|name| is_allowed(name)));
    }

    #[test]
    fn objects_follow_their_layers_new_name() {
        let mut document = Document::default();
        let id = document.allocate_layer_id();
        document.push_layer(Layer::new(id, "Cloisons légères"));
        let line = Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(5.0, 0.0),
        };
        document.add_with(line, Attributes::on_layer(id));
        let encoded = write_r12(&document).unwrap();
        assert!(encoded.notes.iter().any(|n| n.starts_with("1 name of")));
        let back = read(&encoded.bytes).unwrap().document;
        let layer = back.layer(back.objects()[0].attrs.layer).unwrap();
        assert_eq!(layer.name, "Cloisons_legeres");
        let own = document.layers().iter();
        assert!(own.map(|l| &l.name).any(|n| n == "Cloisons légères"));
    }
}
