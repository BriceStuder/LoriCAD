//! The guard of "Plugin objects" (docs/ARCHITECTURE.md): a drawing with no
//! plugin data is written exactly as it would be if plugin objects did not
//! exist. Each fixture is written as it was read, and again after plugin data
//! was kept on an object and taken off again; both writes must be the same,
//! byte for byte, in every format we write. Later stages add here the paths
//! they make (the unreviewed mark): each must leave no trace
//! on a drawing that ends up without plugin data.

use std::path::{Path, PathBuf};

use loricad_core::{Document, ExtEntry};

const FIXTURES: [&str; 6] = [
    "ezdxf_attributes.dxf",
    "ezdxf_dimensions.dxf",
    "ezdxf_layouts.dxf",
    "ezdxf_sample.dxf",
    "ezdxf_splines.dxf",
    "ezdxf_ucs.dxf",
];

const FORMATS: [&str; 2] = ["lcad", "dxf"];

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn written(dir: &Path, name: &str, document: &Document, extension: &str) -> Vec<u8> {
    let path = dir.join(format!("{name}.{extension}"));
    loricad_files::save(&path, document).expect("saves");
    std::fs::read(&path).expect("reads back")
}

#[test]
fn data_kept_and_taken_off_again_leaves_no_trace_in_any_file() {
    let dir = tempfile::tempdir().expect("a folder");
    for name in FIXTURES {
        let plain = loricad_files::load(&fixture(name))
            .expect("the fixture reads")
            .document;
        let mut touched = plain.clone();
        let first = touched.objects()[0].id;
        let typed = ExtEntry {
            data: r#"{"n":1}"#.into(),
            object_type: Some("guarded".into()),
            refs: [("self".to_owned(), vec![first])].into(),
            data_version: 2,
        };
        touched.set_ext(first, "guard.plugin", Some(typed));
        touched.set_drawing_ext("guard.plugin", Some(r#"{"next":2}"#.into()));
        assert!(touched.has_ext());
        touched.set_ext(first, "guard.plugin", None);
        touched.set_drawing_ext("guard.plugin", None);
        for extension in FORMATS {
            let before = written(dir.path(), &format!("{name}.plain"), &plain, extension);
            let after = written(dir.path(), &format!("{name}.touched"), &touched, extension);
            assert!(
                before == after,
                "{name} as .{extension} changed after plugin data came and went"
            );
            let text = String::from_utf8_lossy(&after);
            assert!(!text.contains("guard.plugin"), "{name} as .{extension}");
        }
    }
}

#[test]
fn every_fixture_is_written_the_same_twice() {
    // What the guard compares must not differ between two writes anyway.
    let dir = tempfile::tempdir().expect("a folder");
    for name in FIXTURES {
        let document = loricad_files::load(&fixture(name))
            .expect("the fixture reads")
            .document;
        for extension in FORMATS {
            let one = written(dir.path(), &format!("{name}.one"), &document, extension);
            let two = written(dir.path(), &format!("{name}.two"), &document, extension);
            assert!(
                one == two,
                "{name} as .{extension} is not written the same twice"
            );
        }
    }
}
