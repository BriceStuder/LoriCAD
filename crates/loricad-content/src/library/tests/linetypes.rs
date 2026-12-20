//! Linetypes in the library: the same keeping as patterns (`shelf.rs`), through
//! the shared calls, with a linetype's own names and its whole `.lin` entry.

use loricad_core::linetype::{lin, LinetypeDef};

use super::{open, NOW};
use crate::library::{Library, NameTaken};

const LIN: &str = "\
*FENCE,Fence ----x----x----
A,.25,-.1,[\"x\",STANDARD,S=.1,X=-.05,Y=-.05],-.1

*CENTER,Same name as a stock one
A,1.25,-.25,.25,-.25

*BAD|NAME,A bar
A,.5,-.25
";

fn defs() -> Vec<LinetypeDef> {
    lin::parse(LIN)
        .entries
        .iter()
        .map(|e| LinetypeDef::from_entry(e, false))
        .collect()
}

fn add(lib: &mut Library, taken: NameTaken) -> crate::library::Added {
    lib.add_shelved(&defs(), "Site", false, taken, NOW).unwrap()
}

#[test]
fn an_import_keeps_good_linetypes_whole_and_leaves_built_in_names_out() {
    let (_dir, mut lib) = open();
    let report = add(&mut lib, NameTaken::Cancel);
    assert_eq!(report.added, ["FENCE"]);
    let skipped: Vec<&str> = report.skipped.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(skipped, ["CENTER", "BAD|NAME"]);
    let fence = lib.find_live::<LinetypeDef>("fence").unwrap();
    assert!(fence.complex && !fence.metric);
    assert!(fence.source.contains("[\"x\",STANDARD"));
    assert_eq!(lib.folders_of::<LinetypeDef>(), ["Site"]);
    assert!(lib.patterns().is_empty(), "linetypes are not patterns");
}

#[test]
fn a_linetype_is_renamed_made_favourite_and_restored_from_the_trash() {
    let (_dir, mut lib) = open();
    add(&mut lib, NameTaken::Cancel);
    let id = lib.live::<LinetypeDef>()[0].id;
    lib.set_shelved_favourite::<LinetypeDef>("FENCE", true)
        .unwrap();
    lib.set_shelved_favourite::<LinetypeDef>("hidden2", true)
        .unwrap();
    lib.rename_shelved::<LinetypeDef>(id, "FENCE_POST").unwrap();
    assert_eq!(
        lib.favourites_of::<LinetypeDef>(),
        ["fence_post", "hidden2"]
    );
    assert!(lib.rename_shelved::<LinetypeDef>(id, "DASHED").is_err());
    lib.set_shelved_metric::<LinetypeDef>(id, true).unwrap();
    assert!(lib.find_live::<LinetypeDef>("FENCE_POST").unwrap().metric);
    lib.delete_shelved::<LinetypeDef>(id, NOW).unwrap();
    assert!(lib.live::<LinetypeDef>().is_empty());
    assert_eq!(lib.favourites_of::<LinetypeDef>(), ["hidden2"]);
    assert_eq!(
        lib.restore_shelved::<LinetypeDef>(id).unwrap(),
        "FENCE_POST"
    );
    assert_eq!(lib.empty_shelved_trash::<LinetypeDef>().unwrap(), 0);
}

#[test]
fn a_taken_name_is_kept_beside_and_folders_move_with_their_linetypes() {
    let (_dir, mut lib) = open();
    add(&mut lib, NameTaken::Cancel);
    let report = add(&mut lib, NameTaken::KeepBoth);
    assert_eq!(report.added, ["FENCE_2", "CENTER_2"]);
    lib.rename_shelved_folder::<LinetypeDef>("Site", "Outside/Site")
        .unwrap();
    assert_eq!(lib.shelved_in::<LinetypeDef>("Outside/Site").len(), 3);
    lib.touch_shelved::<LinetypeDef>("FENCE_2").unwrap();
    lib.touch_shelved::<LinetypeDef>("DASHED").unwrap();
    assert_eq!(lib.recents_of::<LinetypeDef>(), ["dashed", "fence_2"]);
    lib.delete_shelved_folder::<LinetypeDef>("Outside", NOW)
        .unwrap();
    assert!(lib.live::<LinetypeDef>().is_empty());
    assert_eq!(lib.trash_of::<LinetypeDef>().len(), 3);
    assert_eq!(lib.recents_of::<LinetypeDef>(), ["dashed"]);
}

#[test]
fn several_linetypes_are_changed_together_or_not_at_all() {
    let (_dir, mut lib) = open();
    add(&mut lib, NameTaken::KeepBoth);
    let ids: Vec<i64> = lib.live::<LinetypeDef>().iter().map(|p| p.id).collect();
    assert_eq!(ids.len(), 2, "FENCE and CENTER_2");
    lib.move_all_shelved::<LinetypeDef>(&ids, "Outside")
        .unwrap();
    assert_eq!(lib.shelved_in::<LinetypeDef>("Outside").len(), 2);
    let with_unknown = [ids[0], 9999];
    assert!(lib
        .move_all_shelved::<LinetypeDef>(&with_unknown, "")
        .is_err());
    assert!(lib
        .delete_all_shelved::<LinetypeDef>(&with_unknown, NOW)
        .is_err());
    assert_eq!(lib.shelved_in::<LinetypeDef>("Outside").len(), 2);

    let names = ["FENCE".to_owned(), "hidden2".to_owned()];
    lib.set_shelved_favourites::<LinetypeDef>(&names, true)
        .unwrap();
    assert_eq!(lib.favourites_of::<LinetypeDef>(), ["fence", "hidden2"]);

    lib.delete_all_shelved::<LinetypeDef>(&ids, NOW).unwrap();
    assert!(lib.live::<LinetypeDef>().is_empty());
    let names = lib.restore_all_shelved::<LinetypeDef>(&ids).unwrap();
    assert_eq!(names.len(), 2);
    assert_eq!(lib.shelved_in::<LinetypeDef>("Outside").len(), 2);
}
