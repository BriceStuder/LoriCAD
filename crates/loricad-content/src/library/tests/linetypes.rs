//! Linetypes in the library: the same keeping as patterns (`shelf.rs`), with
//! a linetype's own names and its whole `.lin` entry kept.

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
    lib.add_linetypes(&defs(), "Site", false, taken, NOW)
        .unwrap()
}

#[test]
fn an_import_keeps_good_linetypes_whole_and_leaves_built_in_names_out() {
    let (_dir, mut lib) = open();
    let report = add(&mut lib, NameTaken::Cancel);
    assert_eq!(report.added, ["FENCE"]);
    let skipped: Vec<&str> = report.skipped.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(skipped, ["CENTER", "BAD|NAME"]);
    let fence = lib.find_linetype("fence").unwrap();
    assert!(fence.complex && !fence.metric);
    assert!(fence.source.contains("[\"x\",STANDARD"));
    assert_eq!(lib.linetype_folders(), ["Site"]);
    assert!(lib.patterns().is_empty(), "linetypes are not patterns");
}

#[test]
fn a_linetype_is_renamed_made_favourite_and_restored_from_the_trash() {
    let (_dir, mut lib) = open();
    add(&mut lib, NameTaken::Cancel);
    let id = lib.linetypes()[0].id;
    lib.set_linetype_favourite("FENCE", true).unwrap();
    lib.set_linetype_favourite("hidden2", true).unwrap();
    lib.rename_linetype(id, "FENCE_POST").unwrap();
    assert_eq!(lib.linetype_favourites(), ["fence_post", "hidden2"]);
    assert!(lib.rename_linetype(id, "DASHED").is_err());
    lib.set_linetype_metric(id, true).unwrap();
    assert!(lib.find_linetype("FENCE_POST").unwrap().metric);
    lib.delete_linetype(id, NOW).unwrap();
    assert!(lib.linetypes().is_empty());
    assert_eq!(lib.linetype_favourites(), ["hidden2"]);
    assert_eq!(lib.restore_linetype(id).unwrap(), "FENCE_POST");
    assert_eq!(lib.empty_linetype_trash().unwrap(), 0);
}

#[test]
fn a_taken_name_is_kept_beside_and_folders_move_with_their_linetypes() {
    let (_dir, mut lib) = open();
    add(&mut lib, NameTaken::Cancel);
    let report = add(&mut lib, NameTaken::KeepBoth);
    assert_eq!(report.added, ["FENCE_2", "CENTER_2"]);
    lib.rename_linetype_folder("Site", "Outside/Site").unwrap();
    assert_eq!(lib.linetypes_in("Outside/Site").len(), 3);
    lib.touch_recent_linetype("FENCE_2").unwrap();
    lib.touch_recent_linetype("DASHED").unwrap();
    assert_eq!(lib.linetype_recents(), ["dashed", "fence_2"]);
    lib.delete_linetype_folder("Outside", NOW).unwrap();
    assert!(lib.linetypes().is_empty());
    assert_eq!(lib.linetype_trash().len(), 3);
    assert_eq!(lib.linetype_recents(), ["dashed"]);
}
