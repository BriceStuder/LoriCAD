//! LEADER entities, as AutoCAD writes them (`private_material/LEADERS1.dxf`): a
//! straight path with its vertices, and a hard reference (340) to the MTEXT
//! it annotates, which is written as an entity of its own.

use loricad_core::leader::Leader;
use loricad_core::{Attributes, Document, Entity};

use super::{hex, Ids};
use crate::dxf::write::{dxf_name, finite, Out};
use crate::FileError;

/// The handles of the texts leaders annotate, made before any entity is
/// written so a leader can name a text that comes after it.
pub(super) fn annotation_ids(document: &Document) -> Vec<loricad_core::EntityId> {
    let mut found: Vec<loricad_core::EntityId> = document
        .objects()
        .iter()
        .filter_map(|o| match &o.entity {
            Entity::Leader(l) => l.annotation,
            _ => None,
        })
        .filter(|id| matches!(document.get(*id), Some(Entity::MText(_))))
        .collect();
    found.sort_by_key(|id| id.0);
    found.dedup();
    found
}

/// What follows the entity header: the whole of the leader's own data.
pub(super) fn entity(
    out: &mut Out,
    ids: &Ids,
    document: &Document,
    (l, attrs): (&Leader, &Attributes),
) -> Result<(), FileError> {
    let annotation = l
        .annotation
        .filter(|id| matches!(document.get(*id), Some(Entity::MText(_))))
        .and_then(|id| ids.annotations.get(&id).copied());
    out.pair(100, "AcDbLeader");
    let style = document.dim_style_named(&l.dim_style_name);
    out.pair(
        3,
        style.map_or("Standard".to_owned(), |s| dxf_name(&s.name)),
    );
    out.pair(71, i32::from(l.arrow));
    out.pair(72, 0);
    out.pair(73, if annotation.is_some() { 0 } else { 3 });
    if l.hookline {
        out.pair(74, i32::from(l.hook_same_direction));
        out.pair(75, 1);
    }
    out.pair(40, finite(l.annotation_size.0)?);
    out.pair(41, finite(l.annotation_size.1)?);
    out.pair(76, l.vertices.len());
    for p in &l.vertices {
        out.point3(10, finite(p.x)?, finite(p.y)?, 0.0);
    }
    if let Some(handle) = annotation {
        out.pair(340, hex(handle));
    }
    // A leader's only size here is its arrowhead's, which a file has as the
    // style's `DIMASZ` times `DIMSCALE`: what it changes in them goes as a
    // dimension's overrides do, the scale being that of its scale zone.
    let base = style.cloned().unwrap_or_default();
    let scale = attrs.annotation_scale.unwrap_or(base.scale);
    let arrow = l.arrow_size / scale;
    let mut changed = Vec::new();
    if scale != base.scale {
        changed.push((40, scale));
    }
    if (arrow - base.arrow_size).abs() > 1e-9 * base.arrow_size.max(arrow) {
        changed.push((41, arrow));
    }
    if !changed.is_empty() {
        out.pair(1001, "ACAD");
        out.pair(1000, "DSTYLE");
        out.pair(1002, "{");
        for (code, value) in changed {
            out.pair(1070, code);
            out.pair(1040, finite(value)?);
        }
        out.pair(1002, "}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use loricad_core::{MText, Point, TextStyleId};

    use super::*;
    use crate::dxf::read::read as read_dxf;
    use crate::dxf::write2000::write;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn drawing() -> Document {
        let mut doc = Document::default();
        // The leader comes before its text, as AutoCAD's do.
        let first_id = loricad_core::EntityId(doc.next_ids().0);
        let mut with_text = Leader::new(vec![p(0.0, 0.0), p(5.0, 6.0), p(7.0, 6.0)], 0.18);
        with_text.hookline = true;
        with_text.annotation = Some(loricad_core::EntityId(first_id.0 + 1));
        with_text.annotation_size = (0.5, 1.5);
        doc.add(Entity::Leader(Box::new(with_text)));
        doc.add(Entity::MText(Box::new(MText::new(
            p(7.1, 6.0),
            0.18,
            "Note",
            TextStyleId::STANDARD,
        ))));
        let mut bare = Leader::new(vec![p(1.0, 1.0), p(9.0, 4.0)], 0.18);
        bare.arrow = false;
        doc.add(Entity::Leader(Box::new(bare)));
        doc
    }

    fn leaders(doc: &Document) -> Vec<Leader> {
        doc.objects()
            .iter()
            .filter_map(|o| match &o.entity {
                Entity::Leader(l) => Some((**l).clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_leader_keeps_its_style_and_the_size_of_its_arrowhead() {
        let mut doc = Document::default();
        doc.set_dim_style(loricad_core::DimStyle {
            name: "Notes".to_owned(),
            scale: 10.0,
            ..loricad_core::DimStyle::default()
        });
        // As its style has it, sized by hand, and by a scale zone at 1:50.
        for (size, zone) in [(25.0, None), (7.0, None), (125.0, Some(50.0))] {
            let mut leader = Leader::new(vec![p(0.0, 0.0), p(900.0, 400.0)], size);
            leader.dim_style_name = "Notes".to_owned();
            let attrs = Attributes {
                annotation_scale: zone,
                ..Attributes::on_layer(loricad_core::LayerId::DEFAULT)
            };
            doc.add_with(Entity::Leader(Box::new(leader)), attrs);
        }
        let bytes = write(&doc).unwrap().bytes;
        let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
        assert_eq!(text.matches("1000\nDSTYLE").count(), 2, "not the first");
        let back = leaders(&read_dxf(&bytes).unwrap().document);
        let sizes: Vec<f64> = back.iter().map(|l| l.arrow_size).collect();
        assert_eq!(sizes, [25.0, 7.0, 125.0]);
        assert!(back.iter().all(|l| l.dim_style_name == "Notes"));
    }

    #[test]
    fn leaders_and_the_text_they_name_read_back() {
        let doc = drawing();
        let back = read_dxf(&write(&doc).unwrap().bytes).unwrap();
        let (a, b) = (leaders(&doc), leaders(&back.document));
        assert_eq!(a.len(), b.len());
        for (was, now) in a.iter().zip(&b) {
            assert_eq!(was.vertices, now.vertices);
            assert_eq!((was.arrow, was.hookline), (now.arrow, now.hookline));
            assert_eq!(was.annotation_size, now.annotation_size);
            assert!((was.arrow_size - now.arrow_size).abs() < 1e-12);
        }
        let text = back.document.leader_annotation(
            back.document
                .objects()
                .iter()
                .find(|o| matches!(o.entity, Entity::Leader(_)))
                .unwrap()
                .id,
        );
        assert_eq!(text.unwrap().contents, "Note");
        assert!(b[1].annotation.is_none());
        assert!(back.document.validate().is_ok());
    }
}
