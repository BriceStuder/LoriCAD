use loricad_core::{Color, Document, Layer, LayerId, LinetypeId, Lineweight};

use super::*;

/// The folder that gives `path` its layer, and the layer's name.
fn given(lib: &Library, path: &str) -> Option<(String, String)> {
    layer_of(lib.folder_layers(), path).map(|(from, l)| (from.clone(), l.name.clone()))
}

fn pair(folder: &str, layer: &str) -> Option<(String, String)> {
    Some((folder.into(), layer.into()))
}

#[test]
fn a_folder_takes_the_layer_of_the_nearest_folder_above_that_has_one() {
    let (_dir, mut lib) = open();
    lib.create_folder("Plumbing/Valves/Bronze").expect("folder");
    let set = |lib: &mut Library, path: &str, name: &str| {
        lib.set_folder_layer(path, Some(&FolderLayer::plain(name)))
            .expect("sets");
    };
    set(&mut lib, "Plumbing", "Pipes");
    assert_eq!(
        given(&lib, "plumbing/valves/bronze"),
        pair("Plumbing", "Pipes")
    );
    set(&mut lib, "Plumbing/Valves", "Valves");
    let lib = &mut reopen(&lib);
    assert_eq!(
        given(lib, "Plumbing/Valves/Bronze"),
        pair("Plumbing/Valves", "Valves")
    );
    lib.set_folder_layer("PLUMBING/valves", None)
        .expect("clears");
    assert_eq!(given(lib, "Plumbing/Valves"), pair("Plumbing", "Pipes"));
    assert_eq!(given(lib, ""), None);
    let plain = FolderLayer::plain("A");
    for nowhere in ["", "Gone"] {
        assert_eq!(
            lib.set_folder_layer(nowhere, Some(&plain)),
            Err(LibraryError::NotFound)
        );
    }
}

#[test]
fn a_layer_follows_its_folder_and_goes_with_it() {
    let (_dir, mut lib) = open();
    lib.create_folder("Plumbing/Valves").expect("folder");
    lib.set_folder_layer("Plumbing/Valves", Some(&FolderLayer::plain("Valves")))
        .expect("sets");
    lib.rename_folder("Plumbing", "Water").expect("renames");
    assert_eq!(given(&lib, "Water/Valves"), pair("Water/Valves", "Valves"));
    lib.delete_folder("Water", NOW).expect("deletes");
    assert!(lib.folder_layers().is_empty());
}

#[test]
fn a_library_without_the_table_gains_it() {
    let (_dir, lib) = open();
    lib.connection()
        .execute_batch("DROP TABLE folder_layers;")
        .expect("drops");
    assert!(reopen(&lib).folder_layers().is_empty());
}

#[test]
fn a_layers_colour_lineweight_and_linetype_are_kept() {
    let (_dir, mut lib) = open();
    lib.create_folder("Plumbing").expect("folder");
    let doc = Document::default();
    let mut layer = Layer::new(LayerId(5), "Pipes");
    layer.color = Color::Rgb(0, 0, 255);
    layer.lineweight = Lineweight(50);
    layer.linetype = LinetypeId::DASHED;
    let kept = FolderLayer::of(&doc, &layer);
    lib.set_folder_layer("Plumbing", Some(&kept)).expect("sets");
    let again = reopen(&lib);
    let (_, read) = &again.folder_layers()[0];
    assert_eq!(read, &kept);
    assert_eq!(read.color(), Color::Rgb(0, 0, 255));
    let linetype = read.linetype.as_ref().expect("a linetype");
    let dashes = &doc
        .linetypes()
        .get(LinetypeId::DASHED)
        .expect("stock")
        .elements;
    assert_eq!(&linetype.elements(doc.units().metric()), dashes);

    assert!(read.same_as(&kept));
    layer.linetype = LinetypeId::CONTINUOUS;
    assert!(!read.same_as(&FolderLayer::of(&doc, &layer)));
}
