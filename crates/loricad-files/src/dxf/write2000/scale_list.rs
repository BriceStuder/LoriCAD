//! Annotation scales. AutoCAD keeps two scales for a viewport: the one it
//! shows the model at, and the one annotative objects take in it, which a
//! viewport without it gets as 1:1. LoriCAD has one, written as both. The
//! viewport's extension dictionary names an `XRECORD`, which names a `SCALE`
//! of the drawing's list (`ACAD_SCALELIST`): 1:1 and the scales in use.
//!
//! A drawing without a viewport of its own (a block file, a clipboard) has
//! no list: AutoCAD then uses its own.

use loricad_core::{same_scale, scale_label, Document, Layout, ViewportId};

use super::outlines::OutlineHandles;
use super::{hex, Handles};
use crate::dxf::write::{finite, Out};
use crate::FileError;

struct Scale {
    handle: u32,
    /// The scale as it reads on the paper (`1:50`).
    label: String,
    /// The label, numbered when another scale of the list has it.
    name: String,
    /// Sheet units per model unit: 20 for 1:50 in a drawing in metres.
    factor: f64,
}

/// The handles a viewport's annotation scale needs.
struct Annotation {
    viewport: u32,
    dictionary: u32,
    record: u32,
    scale: u32,
}

#[derive(Default)]
pub(super) struct ScaleHandles {
    /// The `ACAD_SCALELIST` dictionary.
    list: u32,
    scales: Vec<Scale>,
    viewports: Vec<(ViewportId, Annotation)>,
}

impl ScaleHandles {
    /// Handles for the scales of the viewports of `layouts`, and for the
    /// viewports themselves (a clipped one has its handle already).
    pub fn new(
        document: &Document,
        layouts: &[Layout],
        outlines: &OutlineHandles,
        h: &mut Handles,
    ) -> Self {
        let mut result = Self::default();
        for layout in layouts {
            let real_size = layout.real_size(document.units().insert);
            for (id, viewport) in document.viewports(layout.id) {
                if result.scales.is_empty() {
                    result.list = h.next();
                    // The scale AutoCAD never does without: a unit for a unit.
                    result.scale("1:1".to_owned(), 1.0, h);
                }
                let label = scale_label(viewport.scale / real_size);
                let annotation = Annotation {
                    viewport: outlines
                        .viewports
                        .get(&id)
                        .map_or_else(|| h.next(), |v| v.0),
                    dictionary: h.next(),
                    record: h.next(),
                    scale: result.scale(label, viewport.scale, h),
                };
                result.viewports.push((id, annotation));
            }
        }
        result
    }

    /// The handle of a scale of the list, added when it is not there yet.
    fn scale(&mut self, label: String, factor: f64, h: &mut Handles) -> u32 {
        let alike = self.scales.iter().filter(|s| s.label == label);
        if let Some(scale) = alike.clone().find(|s| same_scale(s.factor, factor)) {
            return scale.handle;
        }
        let name = match alike.count() {
            0 => label.clone(),
            n => format!("{label} ({})", n + 1),
        };
        let handle = h.next();
        self.scales.push(Scale {
            handle,
            label,
            name,
            factor,
        });
        handle
    }

    fn annotation(&self, id: ViewportId) -> Option<&Annotation> {
        self.viewports
            .iter()
            .find(|(viewport, _)| *viewport == id)
            .map(|(_, annotation)| annotation)
    }

    /// The handle a viewport is written under.
    pub fn viewport(&self, id: ViewportId) -> Option<u32> {
        self.annotation(id).map(|a| a.viewport)
    }

    /// How many `SCALE` objects there are.
    pub fn count(&self) -> usize {
        self.scales.len()
    }

    /// The list's entry in the root dictionary.
    pub fn entry(&self) -> Option<(String, u32)> {
        (!self.scales.is_empty()).then(|| ("ACAD_SCALELIST".to_owned(), self.list))
    }

    /// Name a viewport's extension dictionary, right after its handle.
    pub fn extension(&self, out: &mut Out, id: ViewportId) {
        if let Some(annotation) = self.annotation(id) {
            out.pair(102, "{ACAD_XDICTIONARY");
            out.pair(360, hex(annotation.dictionary));
            out.pair(102, "}");
        }
    }

    /// The list with its scales, then each viewport's dictionary and record.
    pub fn objects(&self, out: &mut Out, root: u32) -> Result<(), FileError> {
        if self.scales.is_empty() {
            return Ok(());
        }
        out.pair(0, "DICTIONARY");
        out.pair(5, hex(self.list));
        reactor(out, root);
        out.pair(100, "AcDbDictionary");
        out.pair(281, 1);
        for (i, scale) in self.scales.iter().enumerate() {
            out.pair(3, key(i));
            out.pair(350, hex(scale.handle));
        }
        for (i, scale) in self.scales.iter().enumerate() {
            let (paper, model) = ratio(finite(scale.factor)?);
            out.pair(0, "SCALE");
            out.pair(5, hex(scale.handle));
            reactor(out, self.list);
            out.pair(100, "AcDbScale");
            out.pair(70, 0);
            out.pair(300, &scale.name);
            out.pair(140, finite(paper)?);
            out.pair(141, finite(model)?);
            // Whether it is the list's 1:1, which AutoCAD does not delete.
            out.pair(290, i32::from(i == 0));
        }
        for (_, annotation) in &self.viewports {
            out.pair(0, "DICTIONARY");
            out.pair(5, hex(annotation.dictionary));
            out.pair(330, hex(annotation.viewport));
            out.pair(100, "AcDbDictionary");
            out.pair(280, 1);
            out.pair(281, 1);
            out.pair(3, "ASDK_XREC_ANNOTATION_SCALE_INFO");
            out.pair(360, hex(annotation.record));
            out.pair(0, "XRECORD");
            out.pair(5, hex(annotation.record));
            reactor(out, annotation.dictionary);
            out.pair(100, "AcDbXrecord");
            out.pair(280, 1);
            out.pair(90, 1);
            out.pair(340, hex(annotation.scale));
        }
        Ok(())
    }
}

/// An object's owner, which watches it too.
fn reactor(out: &mut Out, owner: u32) {
    out.pair(102, "{ACAD_REACTORS");
    out.pair(330, hex(owner));
    out.pair(102, "}");
    out.pair(330, hex(owner));
}

/// The key of a scale in the list, as AutoCAD numbers them: A0 to A9, B0...
fn key(index: usize) -> String {
    match u8::try_from(index / 10) {
        Ok(tens) if tens < 26 => format!("{}{}", char::from(b'A' + tens), index % 10),
        _ => format!("Z{index}"),
    }
}

/// Paper units and drawing units: 1 and 50, or 20 and 1 for 1:50 in metres.
fn ratio(factor: f64) -> (f64, f64) {
    let tidy = |n: f64| {
        if same_scale(n, n.round()) {
            n.round()
        } else {
            n
        }
    };
    if factor < 1.0 {
        (1.0, tidy(1.0 / factor))
    } else {
        (tidy(factor), 1.0)
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Entity, InsertUnits, Point};

    use super::*;

    type Object = Vec<(i32, String)>;

    /// A drawing in the unit of `code` with a viewport at each of `scales`,
    /// in sheet units per model unit.
    fn drawing(code: i64, scales: &[f64]) -> Document {
        let mut doc = Document::default();
        let mut units = *doc.units();
        units.insert = InsertUnits::from_code(code).unwrap();
        doc.set_units(units);
        doc.add(Entity::Circle {
            center: Point::new(0.0, 0.0),
            radius: 50.0,
        });
        let (layout, viewport) = doc.new_layout("Layout1", 420.0, 297.0);
        let id = layout.id;
        doc.set_layouts(vec![layout]);
        for &scale in scales {
            let mut viewport = viewport.clone();
            viewport.scale = scale;
            doc.push_viewport(id, viewport);
        }
        doc
    }

    /// The file's objects, each as its pairs.
    fn objects(document: &Document) -> Vec<Object> {
        let written = crate::dxf::write2000::write(document).unwrap();
        let text = String::from_utf8(written.bytes).unwrap();
        let lines: Vec<&str> = text.split("\r\n").collect();
        let mut objects: Vec<Object> = Vec::new();
        for [code, value] in lines.as_chunks::<2>().0 {
            let code = code.trim().parse().unwrap();
            if code == 0 {
                objects.push(Vec::new());
            }
            let object = objects.last_mut().unwrap();
            object.push((code, (*value).to_owned()));
        }
        objects
    }

    fn value(object: &Object, code: i32) -> Option<&str> {
        let found = object.iter().find(|(c, _)| *c == code);
        found.map(|(_, v)| v.as_str())
    }

    fn by_handle<'a>(objects: &'a [Object], handle: &str) -> &'a Object {
        let mut found = objects.iter().filter(|o| value(o, 5) == Some(handle));
        let object = found.next().expect("the handle is in the file");
        assert!(found.next().is_none(), "{handle} is used once");
        object
    }

    /// Name, paper units, drawing units.
    type Read = (String, f64, f64);

    /// Each viewport's display scale and its annotation scale, followed from
    /// the viewport as AutoCAD does; the sheet's own viewport has none.
    fn annotation_scales(objects: &[Object]) -> Vec<(f64, Read)> {
        let number = |o: &Object, code| value(o, code).unwrap().parse::<f64>().unwrap();
        let viewports = objects.iter().filter(|o| o[0].1 == "VIEWPORT");
        viewports
            .filter(|v| value(v, 69) != Some("1"))
            .map(|v| {
                assert_eq!(v[2], (102, "{ACAD_XDICTIONARY".to_owned()));
                let dictionary = by_handle(objects, value(v, 360).unwrap());
                assert_eq!(value(dictionary, 330), value(v, 5));
                assert_eq!(
                    value(dictionary, 3),
                    Some("ASDK_XREC_ANNOTATION_SCALE_INFO")
                );
                let record = by_handle(objects, value(dictionary, 360).unwrap());
                let scale = by_handle(objects, value(record, 340).unwrap());
                assert_eq!(scale[0].1, "SCALE");
                let name = value(scale, 300).unwrap().to_owned();
                (
                    number(v, 41) / number(v, 45),
                    (name, number(scale, 140), number(scale, 141)),
                )
            })
            .collect()
    }

    #[test]
    fn a_viewport_s_annotation_scale_is_its_display_scale() {
        for (unit, scale, name, paper, model) in [
            (4, 0.02, "1:50", 1.0, 50.0),
            (4, 1.0, "1:1", 1.0, 1.0),
            (4, 2.0, "2:1", 2.0, 1.0),
            (4, 1.0 / 75.0, "1:75", 1.0, 75.0),
            (6, 20.0, "1:50", 20.0, 1.0),
            (6, 1.0, "1:1000", 1.0, 1.0),
            (5, 0.2, "1:50", 1.0, 5.0),
        ] {
            let found = annotation_scales(&objects(&drawing(unit, &[scale])));
            let [(display, annotation)] = &found[..] else {
                panic!("one viewport: {found:?}");
            };
            assert_eq!(*annotation, (name.to_owned(), paper, model));
            assert!((display - paper / model).abs() < 1e-9 * display, "{name}");
        }
    }

    #[test]
    fn the_list_has_each_scale_once_under_its_own_name() {
        // Two at 1:50, one at 1:75, and two that both read 1:3.333.
        let scales = [0.02, 0.02, 1.0 / 75.0, 0.3, 0.300_001];
        let objects = objects(&drawing(4, &scales));
        let list = objects.iter().filter(|o| o[0].1 == "SCALE");
        let names: Vec<&str> = list.map(|s| value(s, 300).unwrap()).collect();
        let want = ["1:1", "1:50", "1:75", "1:3.333", "1:3.333 (2)"];
        assert_eq!(names, want);
        let root = objects
            .iter()
            .find(|o| o.contains(&(3, "ACAD_SCALELIST".to_owned())))
            .expect("the root dictionary names the list");
        let at = root.iter().position(|(_, v)| v == "ACAD_SCALELIST");
        let list = by_handle(&objects, &root[at.unwrap() + 1].1);
        assert_eq!(list.iter().filter(|(c, _)| *c == 350).count(), want.len());
        let class = (1, "SCALE".to_owned());
        assert!(objects.iter().any(|o| o[0].1 == "CLASS" && o[1] == class));
    }

    #[test]
    fn a_real_1_to_1_in_metres_is_told_from_a_unit_for_a_unit() {
        let found = annotation_scales(&objects(&drawing(6, &[1000.0])));
        assert_eq!(found[0].1, ("1:1 (2)".to_owned(), 1000.0, 1.0));
    }

    #[test]
    fn a_drawing_without_viewports_leaves_autocad_its_own_list() {
        let mut doc = Document::default();
        doc.add(Entity::Circle {
            center: Point::new(0.0, 0.0),
            radius: 50.0,
        });
        let objects = objects(&doc);
        assert!(objects.iter().all(|o| o[0].1 != "SCALE"));
        assert!(objects.iter().flatten().all(|(_, v)| v != "ACAD_SCALELIST"));
    }

    #[test]
    fn the_keys_of_the_list_never_repeat() {
        assert_eq!([key(0), key(9), key(10), key(16)], ["A0", "A9", "B0", "B6"]);
        let keys: std::collections::HashSet<String> = (0..400).map(key).collect();
        assert_eq!(keys.len(), 400);
    }
}
