//! The current layer in a DXF header: `$CLAYER` (group 8), the layer the next
//! object goes on. The current colour, linetype and lineweight (`$CECOLOR`,
//! `$CELTYPE`, `$CELWEIGHT`) are left out on purpose: a drawing opens with
//! those ByLayer (issue #721).

use loricad_core::Document;

use super::write::{dxf_layer_name, Out};

const VARIABLE: &str = "$CLAYER";

/// Write the current layer under the name its LAYER record has in the same
/// file: AutoCAD may refuse a drawing whose header names a layer it does not
/// have. A frozen layer cannot be current there, so layer 0 is written instead.
pub(super) fn write_header(out: &mut Out, document: &Document) {
    let layer = document.layer(document.current_layer());
    let name = layer
        .filter(|l| !l.frozen)
        .map_or_else(|| "0".to_owned(), |l| dxf_layer_name(document, l));
    out.pair(9, VARIABLE);
    out.pair(8, name);
}

/// The layer name in a header's groups (code, value), as the file spells it.
pub(super) fn name_in<'a>(groups: impl Iterator<Item = (i32, &'a str)>) -> Option<&'a str> {
    let mut variable = "";
    for (code, value) in groups {
        match code {
            9 => variable = value,
            8 if variable == VARIABLE => return Some(value),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use loricad_core::{
        Attr, Attributes, BlockDef, Color, Entity, Layer, LayerId, LinetypeId, Lineweight, Point,
        XrefDef, XrefKind, XrefLayer, XrefPathType, XrefReport,
    };

    use super::*;
    use crate::dxf::{read::read, write::write_r12, write2000::write};

    /// A drawing with `layers`, the last one current.
    fn drawing(layers: &[&str]) -> Document {
        let mut doc = Document::default();
        for name in layers {
            let id = doc.allocate_layer_id();
            doc.push_layer(Layer::new(id, *name));
            assert!(doc.set_current_layer(id));
        }
        doc
    }

    fn current(doc: &Document) -> &str {
        &doc.layer(doc.current_layer()).unwrap().name
    }

    /// The name `$CLAYER` has in the file, and those of its LAYER records, as
    /// they are spelled there.
    fn names(bytes: &[u8]) -> (String, Vec<String>) {
        let text: String = bytes.iter().map(|&b| char::from(b)).collect();
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let pairs: Vec<(i32, &str)> = lines
            .chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| (c[0].parse().unwrap(), c[1]))
            .collect();
        let header = name_in(pairs.iter().copied()).expect("$CLAYER is written");
        let mut layers = Vec::new();
        let mut in_layer = false;
        for (code, value) in &pairs {
            match code {
                0 => in_layer = *value == "LAYER",
                2 if in_layer => layers.push((*value).to_owned()),
                _ => {}
            }
        }
        (header.to_owned(), layers)
    }

    /// A small file whose header names `current` (when given), with a LAYER
    /// record for each (name, flags).
    fn file(current: Option<&str>, layers: &[(&str, &str)]) -> Vec<u8> {
        let mut pairs = vec![(0, "SECTION"), (2, "HEADER")];
        if let Some(name) = current {
            pairs.extend([(9, "$CLAYER"), (8, name)]);
        }
        pairs.extend([(0, "ENDSEC"), (0, "SECTION"), (2, "TABLES")]);
        pairs.extend([(0, "TABLE"), (2, "LAYER")]);
        for (name, flags) in layers {
            pairs.extend([(0, "LAYER"), (2, *name), (70, *flags), (62, "7")]);
        }
        pairs.extend([(0, "ENDTAB"), (0, "ENDSEC"), (0, "EOF")]);
        let lines = pairs
            .iter()
            .map(|(code, v)| format!("{code:>3}\r\n{v}\r\n"));
        lines.collect::<String>().into_bytes()
    }

    #[test]
    fn both_writers_keep_the_current_layer() {
        let doc = drawing(&["Doors", "Walls"]);
        for bytes in [write(&doc).unwrap().bytes, write_r12(&doc).unwrap().bytes] {
            assert_eq!(names(&bytes).0, "Walls");
            let back = read(&bytes).unwrap();
            assert_eq!(current(&back.document), "Walls");
            assert!(back.warnings.is_empty(), "{:?}", back.warnings);
            assert_eq!(back.document.validate(), Ok(()));
        }
        let untouched = write(&Document::default()).unwrap().bytes;
        assert_eq!(names(&untouched).0, "0");
    }

    #[test]
    fn the_header_spells_the_name_as_the_layer_table_does() {
        // Accents, a letter outside Latin-1, and characters DXF forbids.
        for name in ["Cloisons légères", "Ω murs", "a/b:c", "x^2"] {
            let doc = drawing(&["Walls", name]);
            let bytes = write(&doc).unwrap().bytes;
            let (header, layers) = names(&bytes);
            assert!(layers.contains(&header), "{header} in {layers:?}");
            let back = read(&bytes).unwrap().document;
            assert_eq!(current(&back), name.replace(['/', ':'], "_"));
        }
    }

    #[test]
    fn r12_names_the_layer_it_renamed() {
        let doc = drawing(&["Walls", "Cloisons légères"]);
        let bytes = write_r12(&doc).unwrap().bytes;
        let (header, layers) = names(&bytes);
        assert_eq!(header, "Cloisons_legeres");
        assert!(layers.contains(&header), "{layers:?}");
        assert_eq!(current(&read(&bytes).unwrap().document), "Cloisons_legeres");
    }

    #[test]
    fn a_frozen_current_layer_is_written_as_layer_0() {
        let mut doc = drawing(&["Walls"]);
        let mut walls = doc.layer(doc.current_layer()).unwrap().clone();
        walls.frozen = true;
        doc.replace_layer(walls);
        for bytes in [write(&doc).unwrap().bytes, write_r12(&doc).unwrap().bytes] {
            assert_eq!(names(&bytes).0, "0");
        }
    }

    #[test]
    fn the_name_is_found_whatever_its_case_or_its_escapes() {
        let layers = [("0", "0"), ("Murs l\\U+00E9gers", "0")];
        let back = read(&file(Some("MURS L\\U+00E9GERS"), &layers)).unwrap();
        assert_eq!(current(&back.document), "Murs légers");
        // Off or locked, a layer can be current.
        let back = read(&file(Some("Walls"), &[("Walls", "4")])).unwrap();
        assert_eq!(current(&back.document), "Walls");
    }

    #[test]
    fn a_missing_or_frozen_layer_falls_back_to_layer_0() {
        let walls = [("0", "0"), ("Walls", "0")];
        for (named, layers) in [
            (None, walls),
            (Some("Ghost"), walls),
            (Some("Walls"), [("0", "0"), ("Walls", "1")]),
        ] {
            let doc = read(&file(named, &layers)).unwrap().document;
            assert_eq!(doc.current_layer(), LayerId::DEFAULT, "{named:?}");
            assert_eq!(doc.layers().len(), 2, "no layer is made for {named:?}");
        }
    }

    #[test]
    fn a_layer_of_an_external_reference_is_never_current() {
        // Flags 16: dependent on a reference, here one the file does not have.
        let doc = read(&file(Some("base|Walls"), &[("base|Walls", "16")]))
            .unwrap()
            .document;
        assert_eq!(doc.current_layer(), LayerId::DEFAULT);

        // And with its reference, from a file whose header names its layer.
        let mut doc = drawing(&["Doors"]);
        let bound = doc.allocate_layer_id();
        doc.push_layer(Layer::new(bound, "base|Walls"));
        let root = doc.allocate_block_id();
        doc.push_block(std::sync::Arc::new(BlockDef {
            id: root,
            name: "base".into(),
            base: Point::new(0.0, 0.0),
            description: String::new(),
            unit: Default::default(),
            entities: Vec::new(),
            dynamic: None,
        }));
        doc.set_xrefs(vec![XrefDef {
            block: root,
            path: "base.dwg".into(),
            path_type: XrefPathType::Relative,
            kind: XrefKind::Attach,
            unloaded: false,
            stamp: None,
            layers: vec![XrefLayer {
                source: "Walls".into(),
                layer: bound,
            }],
            blocks: Vec::new(),
            clip: None,
            report: XrefReport::default(),
        }]);
        let text = String::from_utf8(write(&doc).unwrap().bytes).unwrap();
        let named = text.replace("$CLAYER\r\n  8\r\nDoors", "$CLAYER\r\n  8\r\nbase|Walls");
        assert_ne!(named, text);
        let back = read(named.as_bytes()).unwrap().document;
        assert_eq!(back.xrefs()[0].layers.len(), 1, "the layer is bound");
        assert_eq!(back.current_layer(), LayerId::DEFAULT);
        assert_eq!(back.validate(), Ok(()));
    }

    #[test]
    fn the_current_colour_linetype_and_lineweight_stay_out() {
        let mut doc = drawing(&["Walls"]);
        doc.set_new_object_style(
            Attr::Set(Color::Rgb(255, 0, 0)),
            Attr::Set(LinetypeId::DASHED),
            Attr::Set(Lineweight(50)),
        );
        for bytes in [write(&doc).unwrap().bytes, write_r12(&doc).unwrap().bytes] {
            let text = String::from_utf8_lossy(&bytes);
            for variable in ["$CECOLOR", "$CELTYPE", "$CELWEIGHT"] {
                assert!(!text.contains(variable), "{variable}");
            }
            let back = read(&bytes).unwrap().document;
            assert_eq!(
                back.new_object_style(),
                (&Attr::ByLayer, &Attr::ByLayer, &Attr::ByLayer)
            );
        }
    }

    #[test]
    fn pasting_a_file_leaves_the_drawings_own_current_layer() {
        let mut source = drawing(&["Walls"]);
        let line = Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(5.0, 0.0),
        };
        source.add_with(line, Attributes::on_layer(LayerId::DEFAULT));
        let source = read(&write(&source).unwrap().bytes).unwrap().document;
        assert_eq!(current(&source), "Walls");

        let mut target = drawing(&["Doors"]);
        let loose = loricad_core::Placement::Loose { dx: 0.0, dy: 0.0 };
        target.absorb(&source, &loose, None);
        assert_eq!(current(&target), "Doors");
        assert_eq!(target.objects()[0].attrs.layer, LayerId::DEFAULT);
        assert_eq!(target.layers().len(), 2, "Walls holds nothing");
    }
}
