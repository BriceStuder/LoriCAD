use super::keys::step;
use super::*;

#[test]
fn step_skips_disabled_rows_and_wraps() {
    let rows = [true, false, true, true];
    assert_eq!(step(&rows, None, true), Some(0));
    assert_eq!(step(&rows, None, false), Some(3));
    assert_eq!(step(&rows, Some(0), true), Some(2));
    assert_eq!(step(&rows, Some(2), false), Some(0));
    assert_eq!(step(&rows, Some(3), true), Some(0));
    assert_eq!(step(&[false, false], None, true), None);
    assert_eq!(step(&[], None, true), None);
}

#[test]
fn every_pane_has_a_heading_and_the_menu_opens_on_recent() {
    for e in &ENTRIES {
        assert_eq!(e.opens_pane(), !e.heading.is_empty(), "{}", e.label);
    }
    assert!(ENTRIES[OPEN_ROW].pane == Pane::Recent);
    assert!(ENTRIES[APP_ROWS..].iter().all(|e| !e.opens_pane()));
}

#[test]
fn every_command_the_menu_raises_is_registered() {
    let registry = crate::commands::build_registry();
    let mut ids: Vec<&str> = ENTRIES.iter().filter_map(|e| e.run).collect();
    for e in &ENTRIES {
        if let Pane::Choices(choices) = e.pane {
            ids.extend(choices.iter().map(|c| c.id));
        }
    }
    ids.push("file.new");
    for id in ids {
        assert!(registry.get(id).is_some(), "{id} is not a command");
    }
}
