//! Which items are chosen after a run of clicks, and what is said of them.

use super::*;

/// Five items, with `clicks` done one after the other; the lead and what
/// is chosen.
fn after(clicks: &[(u32, How)]) -> (Option<u32>, Vec<u32>) {
    let (mut lead, mut picks) = (None, Picks::default());
    for (item, how) in clicks {
        (lead, picks) = Choice::new(lead, &picks, vec![1, 2, 3, 4, 5]).click(item, *how);
    }
    let choice = Choice::new(lead, &picks, vec![1, 2, 3, 4, 5]);
    (lead, choice.chosen().to_vec())
}

#[test]
fn a_click_chooses_one_and_ctrl_adds_or_takes_out() {
    use How::{Only, Toggle};
    assert_eq!(after(&[(2, Only), (4, Only)]), (Some(4), vec![4]));
    assert_eq!(after(&[(2, Only), (4, Toggle)]), (Some(4), vec![2, 4]));
    let out = after(&[(2, Only), (4, Toggle), (2, Toggle)]);
    assert_eq!(out, (Some(4), vec![4]));
    assert_eq!(after(&[(2, Only), (2, Toggle)]), (None, vec![]));
    assert_eq!(after(&[(2, Toggle)]), (Some(2), vec![2]));
}

#[test]
fn shift_chooses_the_run_from_the_last_item_clicked() {
    use How::{AddRange, Only, Range, Toggle};
    assert_eq!(after(&[(2, Only), (4, Range)]), (Some(4), vec![2, 3, 4]));
    // The run counts from the same item until another is clicked.
    let back = after(&[(3, Only), (5, Range), (1, Range)]);
    assert_eq!(back, (Some(1), vec![1, 2, 3]));
    let added = after(&[(1, Only), (4, Toggle), (5, AddRange)]);
    assert_eq!(added, (Some(5), vec![1, 4, 5]));
    assert_eq!(after(&[(3, Range)]), (Some(3), vec![3]));
}

#[test]
fn items_no_longer_shown_are_left_out() {
    let first = Choice::new(None, &Picks::default(), vec![1, 2, 3]);
    let (lead, picks) = first.click(&1, How::Only);
    let (lead, picks) = Choice::new(lead, &picks, vec![1, 2, 3]).click(&3, How::Range);
    let narrowed = Choice::new(lead, &picks, vec![2, 3]);
    assert_eq!(narrowed.chosen(), [2, 3]);
    assert_eq!(narrowed.with(&2), [2, 3]);
    assert_eq!(narrowed.with(&9), [9]);
    // Something else set the lead alone: back to one.
    assert_eq!(Choice::new(Some(9), &picks, vec![1, 2, 3, 9]).chosen(), [9]);
}

#[test]
fn many_items_added_are_counted_and_a_few_are_said_in_full() {
    let say = |done: &[&str], left: &[&str]| {
        let own = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect();
        added_text(own(done), own(left))
    };
    assert_eq!(say(&["A."], &["B."]), "A. B.");
    assert_eq!(say(&[], &[]), "");
    assert_eq!(say(&["A."; 4], &["B."]), "4 items added to the library. B.");
    assert!(say(&["A."], &["B."; 3]).starts_with("A. 3 items not added"));
}

#[test]
fn every_item_shown_is_chosen_at_once() {
    let one = Choice::new(Some(2), &Picks::default(), vec![1, 2, 3]);
    assert_eq!(one.all(false), None);
    let (lead, picks) = one.all(true).expect("three items");
    assert_eq!(lead, Some(2));
    let all = Choice::new(lead, &picks, vec![1, 2, 3]);
    assert_eq!(all.chosen(), [1, 2, 3]);
    let nothing = Choice::new(None::<u32>, &Picks::default(), vec![]);
    assert_eq!(nothing.all(true), None);
}

#[test]
fn with_no_order_only_one_item_is_chosen() {
    let (lead, picks) = Choice::new(Some(1), &Picks::default(), vec![]).click(&2, How::Toggle);
    assert_eq!(Choice::new(lead, &picks, vec![]).chosen(), [2]);
}
