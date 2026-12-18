//! DIMENSION entities. A dimension is rebuilt from its definition points, its
//! style (by name, with what it changes there: `dimstyle`) and its text; the
//! picture AutoCAD kept in the anonymous block is not read, ours is drawn from
//! the points.
//!
//! Every kind is read (`dimension_import`, shared with the DWG reader). An
//! arc length and a jogged radius are entities of their own, `ARC_DIMENSION`
//! and `LARGE_RADIAL_DIMENSION`, with the groups of a DIMENSION.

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
            None => self.skip(match record.name.as_str() {
                "DIMENSION" => "DIMENSION (kind)",
                name => name,
            }),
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
        // Group 71 is the place of the text before it is the arc's leader.
        let own = record
            .groups
            .iter()
            .skip_while(|g| g.code != 100 || g.value != "AcDbArcDimension");
        Parts {
            kind: match record.name.as_str() {
                "ARC_DIMENSION" => 8,
                "LARGE_RADIAL_DIMENSION" => 9,
                _ => flags & 15,
            },
            arc_leader: own.into_iter().any(|g| g.code == 71 && g.value == "1"),
            measurement: record.number(42),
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
    use loricad_core::{DimKind, DimText, Point};

    /// The dimensions of a file of this one entity, and what it warns of.
    fn read_one(entity: &str) -> (Vec<Dimension>, Vec<String>) {
        let text = format!("0\nSECTION\n2\nENTITIES\n0\n{entity}0\nENDSEC\n0\nEOF\n");
        let loaded = super::super::read(text.as_bytes()).unwrap();
        let dimensions = loaded.document.objects().iter();
        let dimensions = dimensions.filter_map(|o| match &o.entity {
            Entity::Dimension(d) => Some((**d).clone()),
            _ => None,
        });
        (dimensions.collect(), loaded.warnings)
    }

    /// As AutoCAD saves an arc of more than half a circle after MIRROR: its
    /// ends clockwise, and the angles (40, 41) of before.
    #[test]
    fn an_arc_dimension_is_read_with_its_leader() {
        for (leader, flag) in [(false, 0), (true, 1)] {
            let (found, warnings) = read_one(&format!(
                "ARC_DIMENSION\n8\n0\n100\nAcDbDimension\n10\n-9\n20\n-9\n70\n37\n71\n5\n\
                 42\n47.12388980384689\n1\n <> \n100\nAcDbArcDimension\n13\n0\n23\n10\n\
                 14\n10\n24\n0\n15\n0\n25\n0\n70\n0\n40\n0\n41\n1.5\n71\n{flag}\n"
            ));
            assert_eq!(found.len(), 1, "{warnings:?}");
            assert!((found[0].measurement().unwrap() - 47.12388980384689).abs() < 1e-9);
            assert!(matches!(found[0].kind, DimKind::ArcLength { leader: l, .. } if l == leader));
            assert_eq!(found[0].text, DimText::Custom(" <> ".into()));
        }
    }

    #[test]
    fn a_large_radial_dimension_is_a_jogged_radius() {
        let (found, warnings) = read_one(
            "LARGE_RADIAL_DIMENSION\n8\n0\n100\nAcDbDimension\n10\n0\n20\n0\n70\n41\n71\n5\n\
             42\n50\n100\nAcDbRadialDimensionLarge\n13\n20\n23\n20\n14\n25\n24\n30\n\
             15\n30\n25\n40\n40\n0\n",
        );
        assert_eq!(found.len(), 1, "{warnings:?}");
        assert_eq!(found[0].measurement(), Some(50.0));
        let jog = Some((Point::new(20.0, 20.0), Point::new(25.0, 30.0)));
        assert!(matches!(found[0].kind, DimKind::Radial { jog: j, .. } if j == jog));
    }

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
