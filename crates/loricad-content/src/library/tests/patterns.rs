//! Hatch patterns in the library.

use loricad_core::hatch::PatternCatalog;

use super::{open, NOW};
use crate::library::{Library, LibraryError, NameTaken};

const PAT: &str = "\
*BRICK, Brick wall
0, 0,0, 0,6.35
90, 0,0, 6.35,6.35, 6.35,-6.35

*ANSI31, Same name as a built-in one
45, 0,0, 0,3.175

*BAD NAME, A space
0, 0,0, 0,1
";

fn defs() -> Vec<loricad_core::hatch::PatternDef> {
    PatternCatalog::parse(PAT).patterns
}

fn add(lib: &mut Library, folder: &str, taken: NameTaken) -> crate::library::PatternImport {
    lib.add_patterns(&defs(), folder, true, taken, NOW).unwrap()
}

#[test]
fn an_import_keeps_good_patterns_and_says_why_others_are_left_out() {
    let (_dir, mut lib) = open();
    let report = add(&mut lib, "Walls", NameTaken::Cancel);
    assert_eq!(report.added, ["BRICK"]);
    let skipped: Vec<&str> = report.skipped.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(skipped, ["ANSI31", "BAD NAME"]);
    let brick = lib.find_pattern("brick").unwrap();
    assert!(brick.metric);
    assert_eq!(brick.description, "Brick wall");
    assert_eq!(brick.lines.len(), 2);
    assert_eq!(brick.lines[1].dashes, [6.35, -6.35]);
    assert_eq!(lib.pattern_folders(), ["Walls"]);
    assert_eq!(lib.patterns_in("Walls").len(), 1);
    assert!(lib.patterns_in("").is_empty());
}

#[test]
fn a_taken_name_is_left_out_kept_beside_or_replaced() {
    let (_dir, mut lib) = open();
    add(&mut lib, "", NameTaken::Cancel);
    let report = add(&mut lib, "", NameTaken::Cancel);
    assert!(report.added.is_empty());
    let report = add(&mut lib, "", NameTaken::KeepBoth);
    // A built-in name is kept under a new name too.
    assert_eq!(report.added, ["BRICK_2", "ANSI31_2"]);
    let first = lib
        .patterns()
        .iter()
        .find(|p| p.name() == "BRICK")
        .unwrap()
        .id;
    let report = add(&mut lib, "", NameTaken::Replace);
    assert_eq!(report.added, ["BRICK"]);
    assert_eq!(lib.patterns().len(), 3);
    assert_eq!(lib.pattern_trash().len(), 1);
    assert_eq!(lib.pattern_trash()[0].id, first);
}

#[test]
fn a_pattern_is_renamed_described_put_in_inches_and_moved() {
    let (_dir, mut lib) = open();
    add(&mut lib, "", NameTaken::Cancel);
    let id = lib.patterns()[0].id;
    lib.set_pattern_favourite("BRICK", true).unwrap();
    lib.rename_pattern(id, "  Wall ").unwrap();
    assert!(lib.find_pattern("BRICK").is_none());
    assert_eq!(lib.find_pattern("WALL").unwrap().name, "Wall");
    assert!(lib.is_favourite_pattern("wall"));
    assert!(matches!(
        lib.rename_pattern(id, "net"),
        Err(LibraryError::InvalidName(_))
    ));
    lib.set_pattern_description(id, "Bricks\nlaid flat")
        .unwrap();
    lib.set_pattern_metric(id, false).unwrap();
    let wall = lib.find_pattern("Wall").unwrap();
    assert_eq!(wall.description, "Bricks laid flat");
    assert!(!wall.metric);
    assert_eq!(wall.lines[0].delta, (0.0, 6.35));
    lib.move_pattern(id, "Masonry/Old").unwrap();
    assert_eq!(lib.pattern_folders(), ["Masonry", "Masonry/Old"]);
    lib.rename_pattern_folder("Masonry", "Stone").unwrap();
    assert_eq!(lib.pattern(id).unwrap().folder, "Stone/Old");
    assert_eq!(lib.pattern_folders(), ["Stone", "Stone/Old"]);
}

#[test]
fn the_trash_keeps_a_pattern_until_it_is_restored_or_emptied() {
    let (_dir, mut lib) = open();
    add(&mut lib, "Walls", NameTaken::Cancel);
    let id = lib.patterns()[0].id;
    lib.set_pattern_favourite("BRICK", true).unwrap();
    lib.delete_pattern_folder("Walls", NOW).unwrap();
    assert!(lib.patterns().is_empty());
    assert!(lib.pattern_folders().is_empty());
    assert!(lib.pattern_favourites().is_empty());
    // A new BRICK takes the name; the restored one gets another.
    add(&mut lib, "", NameTaken::Cancel);
    assert_eq!(lib.restore_pattern(id).unwrap(), "BRICK_2");
    assert_eq!(lib.pattern(id).unwrap().folder, "Walls");
    lib.delete_pattern(id, NOW).unwrap();
    assert_eq!(lib.empty_pattern_trash().unwrap(), 1);
    assert!(lib.pattern(id).is_none());
}

#[test]
fn a_built_in_pattern_can_be_a_favourite() {
    let (_dir, mut lib) = open();
    lib.set_pattern_favourite("ANSI31", true).unwrap();
    lib.set_pattern_favourite("Standard", true).unwrap();
    assert_eq!(lib.pattern_favourites(), ["ansi31", "standard"]);
    lib.set_pattern_favourite("ansi31", false).unwrap();
    assert_eq!(lib.pattern_favourites(), ["standard"]);
    assert!(lib.set_pattern_favourite("NOSUCH", true).is_err());
}

#[test]
fn patterns_are_kept_when_the_library_is_opened_again() {
    let (dir, mut lib) = open();
    add(&mut lib, "Walls", NameTaken::Cancel);
    drop(lib);
    let lib = Library::open(&dir.path().join("Library")).unwrap();
    assert_eq!(lib.patterns().len(), 1);
    assert!(lib.find_pattern("BRICK").unwrap().metric);
}

#[test]
fn the_patterns_last_used_come_first_in_recent() {
    let (_dir, mut lib) = open();
    add(&mut lib, "Walls", NameTaken::Cancel);
    lib.touch_recent_pattern("ANSI31").unwrap();
    lib.touch_recent_pattern("brick").unwrap();
    lib.touch_recent_pattern("ANSI31").unwrap();
    assert_eq!(lib.pattern_recents(), ["ansi31", "brick"]);
    assert!(lib.touch_recent_pattern("NOSUCH").is_err());
    let id = lib.patterns()[0].id;
    lib.rename_pattern(id, "WALL").unwrap();
    assert_eq!(lib.pattern_recents(), ["ansi31", "wall"]);
    let lib2 = super::reopen(&lib);
    assert_eq!(lib2.pattern_recents(), ["ansi31", "wall"]);
    lib.delete_pattern(id, NOW).unwrap();
    assert_eq!(lib.pattern_recents(), ["ansi31"]);
}
