use loricad_core::{Entity, Point};
use loricad_files::{DxfFormat, FileFormat};

use super::*;
use crate::test_support::{add_block, drawing_with, drawing_with_nested};

fn write(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).expect("write");
    path
}

#[test]
fn a_drawing_with_objects_is_one_block_named_after_the_file() {
    let (mut doc, outer, _) = drawing_with_nested("bolt", "nut");
    let bolt = doc.block(outer).expect("bolt").clone();
    doc.add(Entity::Insert(Box::new(loricad_core::Insert::new(
        bolt,
        Point::new(0.0, 0.0),
    ))));
    let dir = tempfile::tempdir().expect("dir");
    let path = write(
        &dir,
        "Fitting.DXF",
        &DxfFormat.write(&doc).expect("dxf").bytes,
    );
    let FileBlock::One { file, .. } = read_file_block(&path).expect("read") else {
        panic!("expected one block");
    };
    assert_eq!(file.name(), "Fitting");
    let names: Vec<_> = file
        .drawing()
        .blocks()
        .iter()
        .map(|b| b.name.clone())
        .collect();
    assert!(names.contains(&"bolt".to_owned()), "{names:?}");
    assert!(names.contains(&"nut".to_owned()), "{names:?}");
}

#[test]
fn a_block_file_is_the_block_it_holds() {
    let (doc, id) = drawing_with("valve", 2.0);
    let (block, _) = BlockFile::from_block(&doc, id, &[]).expect("block");
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("anything.lcblock");
    block.save(&path).expect("save");
    let FileBlock::One { file, .. } = read_file_block(&path).expect("read") else {
        panic!("expected one block");
    };
    assert_eq!(file.name(), "valve");
}

#[test]
fn an_empty_model_space_gives_the_blocks_no_other_one_nests() {
    let (mut doc, _, _) = drawing_with_nested("bolt", "nut");
    add_block(&mut doc, "spare", "Symbols", 9.0, &[]);
    let dir = tempfile::tempdir().expect("dir");
    let path = write(
        &dir,
        "Library.dxf",
        &DxfFormat.write(&doc).expect("dxf").bytes,
    );
    let FileBlock::Blocks { drawing, roots, .. } = read_file_block(&path).expect("read") else {
        panic!("expected the file's blocks");
    };
    let names: Vec<_> = roots
        .iter()
        .filter_map(|id| drawing.block(*id).map(|b| b.name.clone()))
        .collect();
    assert_eq!(names, ["bolt", "spare"]);
}

#[test]
fn a_drawing_with_nothing_is_empty() {
    let dir = tempfile::tempdir().expect("dir");
    let doc = loricad_core::Document::default();
    let path = write(
        &dir,
        "Blank.dxf",
        &DxfFormat.write(&doc).expect("dxf").bytes,
    );
    assert!(matches!(read_file_block(&path), Ok(FileBlock::Empty)));
}

#[test]
fn a_file_that_is_not_a_drawing_is_refused() {
    let dir = tempfile::tempdir().expect("dir");
    let path = write(&dir, "broken.dxf", b"not a drawing");
    assert!(read_file_block(&path).is_err());
}
