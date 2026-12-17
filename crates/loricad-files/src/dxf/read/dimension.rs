//! DIMENSION entities. A dimension is rebuilt from its definition points, its
//! style (by name, with what it changes there: `dimstyle`) and its text; the
//! picture AutoCAD kept in the anonymous block is not read, ours is drawn from
//! the points.
//!
//! Linear and aligned, radius, diameter, angular (from three points and from
//! two lines) and ordinate dimensions are read, and a large radial dimension
//! as a jogged radius (`dimension_import`, shared with the DWG reader).
//! `ARC_DIMENSION` and the others are skipped by name.

use loricad_core::{Dimension, Entity};

use super::{decode, Importer, Record};
use crate::dimension_import::Parts;

fn degrees(record: &Record, code: i32) -> Option<f64> {
    record.number(code).map(f64::to_radians)
}

impl Importer {
    /// Put the table in the drawing, `Standard` first and current.
    pub(super) fn finish_dim_styles(&mut self) {
        std::mem::take(&mut self.dim_styles.table).install(&mut self.document);
    }

    pub(super) fn dimension(&mut self, record: &Record) {
        match self.read_dimension(record) {
            Some(dimension) if dimension.measurement().is_some() => {
                self.add(record, Entity::Dimension(Box::new(dimension)));
            }
            Some(_) => self.damaged += 1,
            None => self.skip("DIMENSION (kind)"),
        }
    }

    fn read_dimension(&self, record: &Record) -> Option<Dimension> {
        // AutoCAD leaves the type out when it is 0 (a rotated, horizontal
        // or vertical dimension), as DXF lets it.
        let flags = record.int(70).unwrap_or(0);
        let at = |x: i32| Self::point(record, x, x + 10);
        // An R12 file AutoCAD writes names no style on any dimension, whatever
        // style it is in: the stock one is nearer than AutoCAD's `Standard`,
        // which is in inches.
        let styles = &self.dim_styles.table;
        let named = record.text(3).and_then(|name| styles.find(&decode(name)));
        let style = styles.changed(named, &self.dim_overrides(record));
        let large = record
            .groups
            .iter()
            .any(|g| g.code == 100 && g.value == "AcDbRadialDimensionLarge");
        Parts {
            kind: flags & 15,
            large,
            x_datum: flags & 64 != 0,
            p10: at(10),
            p13: at(13),
            p14: at(14),
            p15: at(15),
            p16: at(16),
            rotation: degrees(record, 50).unwrap_or(0.0),
            oblique: degrees(record, 52),
            horizontal: degrees(record, 51).unwrap_or(0.0),
            leader_length: record.number(40),
            text: record.text(1).map(decode).unwrap_or_default(),
            text_position: at(11).filter(|_| flags & 128 != 0),
            text_angle: degrees(record, 53),
        }
        .build(&style)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::DimText;

    /// As AutoCAD 2018 saves a horizontal dimension: no type (70), as it is
    /// 0, and no rotation (50), as it is 0.
    #[test]
    fn a_dimension_without_a_type_is_a_rotated_one() {
        let mut text = String::from("0\nSECTION\n2\nENTITIES\n0\nDIMENSION\n8\n0\n");
        for (code, value) in [
            (100, "AcDbDimension"),
            (10, "136.27"),
            (20, "135.31"),
            (11, "109.75"),
            (21, "139.27"),
            (1, "<> TYP"),
            (71, "5"),
            (42, "-1.0"),
            (3, "Standard"),
            (100, "AcDbAlignedDimension"),
            (13, "59.75"),
            (23, "124.5"),
            (14, "159.75"),
            (24, "124.5"),
            (100, "AcDbRotatedDimension"),
        ] {
            text.push_str(&format!("{code}\n{value}\n"));
        }
        text.push_str("0\nENDSEC\n0\nEOF\n");
        let loaded = super::super::read(text.as_bytes()).unwrap();
        let found: Vec<_> = loaded
            .document
            .objects()
            .iter()
            .filter_map(|o| match &o.entity {
                Entity::Dimension(d) => Some(d.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(found.len(), 1, "{:?}", loaded.warnings);
        assert!((found[0].measurement().unwrap() - 100.0).abs() < 1e-9);
        assert_eq!(found[0].text, DimText::Custom("<> TYP".into()));
    }
}
