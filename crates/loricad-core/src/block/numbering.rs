//! "+1" numbering of attributes: the value offered to a new insert of a
//! block for an attribute whose definition is `numbered`.
//!
//! The series is that of the block's last insert (the newest one still in
//! the drawing, in the Model tab or on a layout; inserts nested in other
//! blocks do not count): its value's last number, with the text around it.
//! Every insert of the block whose value is that same text around a number
//! belongs to the series, and the offer is the highest of their numbers plus
//! one, as wide as the last value's number (leading zeros kept, more digits
//! when it overflows: `A-99` gives `A-100`). Gaps are not filled. Nothing is
//! offered (the caller keeps the default) when the block has no insert yet
//! or the last value holds no number.

use super::attribute::AttributeDefinitionId;
use super::BlockId;
use crate::{Document, Entity};

/// The value "+1" offers for the attribute `definition` of a new insert of
/// `block`, or `None` to keep the definition's default.
pub fn offered_value(
    doc: &Document,
    block: BlockId,
    definition: AttributeDefinitionId,
) -> Option<String> {
    let mut placed: Vec<(crate::EntityId, String)> = doc
        .objects()
        .iter()
        .filter_map(|o| match &o.entity {
            Entity::Insert(i) if i.block.id == block => i
                .attributes
                .iter()
                .find(|r| r.source == Some(definition))
                .map(|r| (o.id, r.value.display())),
            _ => None,
        })
        .collect();
    placed.sort_by_key(|(id, _)| *id);
    let (_, last) = placed.last()?;
    next_in_series(last, placed.iter().map(|(_, v)| v.as_str()))
}

/// The next value of the series `last` starts (the text around its last
/// number), counting the numbers of every value in `values` that belongs
/// to it; `None` when `last` holds no number.
pub fn next_in_series<'a>(last: &str, values: impl Iterator<Item = &'a str>) -> Option<String> {
    let (prefix, digits, suffix) = split_last_number(last)?;
    let mut highest = digits.to_owned();
    for value in values {
        if let Some(number) = number_in(value, prefix, suffix) {
            if greater(number, &highest) {
                highest = number.to_owned();
            }
        }
    }
    let next = add_one(&highest);
    let width = digits.len();
    let padded = if next.len() < width {
        format!("{}{next}", "0".repeat(width - next.len()))
    } else {
        next
    };
    Some(format!("{prefix}{padded}{suffix}"))
}

/// `value` split around its last run of ASCII digits.
fn split_last_number(value: &str) -> Option<(&str, &str, &str)> {
    let end = value.rfind(|c: char| c.is_ascii_digit())? + 1;
    let start = value[..end]
        .rfind(|c: char| !c.is_ascii_digit())
        .map_or(0, |i| {
            i + value[i..].chars().next().map_or(1, char::len_utf8)
        });
    Some((&value[..start], &value[start..end], &value[end..]))
}

/// The digits of `value` when it is `prefix`, a number, then `suffix`.
fn number_in<'a>(value: &'a str, prefix: &str, suffix: &str) -> Option<&'a str> {
    let middle = value.strip_prefix(prefix)?.strip_suffix(suffix)?;
    (!middle.is_empty() && middle.bytes().all(|b| b.is_ascii_digit())).then_some(middle)
}

/// Whether the decimal number `a` is greater than `b`, at any length.
fn greater(a: &str, b: &str) -> bool {
    let a = a.trim_start_matches('0');
    let b = b.trim_start_matches('0');
    (a.len(), a) > (b.len(), b)
}

/// The decimal number `digits` plus one, without leading zeros.
fn add_one(digits: &str) -> String {
    let mut out: Vec<u8> = digits.trim_start_matches('0').bytes().collect();
    let mut i = out.len();
    loop {
        if i == 0 {
            out.insert(0, b'1');
            break;
        }
        i -= 1;
        if out[i] == b'9' {
            out[i] = b'0';
        } else {
            out[i] += 1;
            break;
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(last: &str, others: &[&str]) -> Option<String> {
        next_in_series(last, others.iter().copied().chain([last]))
    }

    #[test]
    fn the_last_number_goes_up_by_one_and_keeps_its_zeros() {
        assert_eq!(next("P-01", &[]).as_deref(), Some("P-02"));
        assert_eq!(next("P-09", &[]).as_deref(), Some("P-10"));
        assert_eq!(next("01", &[]).as_deref(), Some("02"));
        assert_eq!(next("7", &[]).as_deref(), Some("8"));
        assert_eq!(next("A-99", &[]).as_deref(), Some("A-100"));
        assert_eq!(next("000", &[]).as_deref(), Some("001"));
    }

    #[test]
    fn only_the_last_number_counts_and_the_text_around_it_stays() {
        assert_eq!(next("R2-05", &[]).as_deref(), Some("R2-06"));
        assert_eq!(next("Pièce 3 bis", &[]).as_deref(), Some("Pièce 4 bis"));
        assert_eq!(next("é9", &[]).as_deref(), Some("é10"));
    }

    #[test]
    fn the_highest_of_the_series_wins_and_gaps_stay() {
        assert_eq!(next("P-01", &["P-05", "P-03"]).as_deref(), Some("P-06"));
        // Another series is not counted.
        assert_eq!(next("Q-10", &["P-50"]).as_deref(), Some("Q-11"));
        // Nor a value with more than a number between the same ends.
        assert_eq!(next("P-1", &["P-x9", "P-"]).as_deref(), Some("P-2"));
    }

    #[test]
    fn a_value_with_no_number_offers_nothing() {
        assert_eq!(next("Cuisine", &["Cuisine1"]), None);
        assert_eq!(next("", &[]), None);
    }

    #[test]
    fn huge_numbers_do_not_overflow() {
        let big = "9".repeat(40);
        assert_eq!(next(&big, &[]), Some(format!("1{}", "0".repeat(40))));
    }
}
