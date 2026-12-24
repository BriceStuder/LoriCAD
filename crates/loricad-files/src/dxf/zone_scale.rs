//! What LoriCAD keeps in a DXF of its scale zones, which AutoCAD has nothing
//! like: the scale an annotation was sized for, as XDATA under LoriCAD's
//! registered application (`1001 LORICAD`, `1000 ZoneScale`, `1040` drawing
//! units to a unit of paper; AutoCAD scales a `1041` or a `1042` with the
//! object, but not a `1040`), and whether the drawing sizes annotations by
//! zone, as an `XRECORD` in the named object dictionary.

use loricad_core::{is_annotation, Attributes, Document, Entity};

use super::model_freeze::APP;
use super::write::{finite, Out};
use super::write2000::hex;
use crate::FileError;

/// The marker naming the scale inside the application's data.
pub(super) const ZONE_SCALE: &str = "ZoneScale";
/// The marker naming the scale a viewport was given, paper units to a drawing
/// unit, on one zoomed since.
pub(super) const GIVEN_SCALE: &str = "GivenScale";
/// The key of the drawing's switch in the named object dictionary, and the
/// text that tells its record from any other.
pub(super) const SIZING_KEY: &str = "LORICAD_ZONE_SIZING";
const SIZING_TAG: &str = "loricad.zone_sizing";

/// The scale to write with an object, after the marker that names it.
fn scale_of(entity: &Entity, attrs: &Attributes) -> Option<(&'static str, f64)> {
    match entity {
        Entity::Viewport(v) => Some((GIVEN_SCALE, v.given_scale?)),
        _ if is_annotation(entity) => Some((ZONE_SCALE, attrs.annotation_scale?)),
        _ => None,
    }
}

/// Whether an annotation, in a block or loose in the drawing, was sized by a
/// zone, or a viewport zoomed off its scale (and so the APPID is needed).
pub(super) fn any(document: &Document) -> bool {
    let children = document.blocks().iter().flat_map(|b| &b.entities);
    let sized = |e: &Entity, a: &Attributes| scale_of(e, a).is_some();
    let mut objects = document.objects().iter();
    objects.any(|o| sized(&o.entity, &o.attrs))
        || children.into_iter().any(|c| sized(&c.entity, &c.attrs))
}

/// The annotation's or viewport's XDATA, last in its record; nothing for
/// other objects and for one with no scale to keep.
pub(super) fn write(out: &mut Out, entity: &Entity, attrs: &Attributes) -> Result<(), FileError> {
    if let Some((marker, scale)) = scale_of(entity, attrs) {
        out.pair(1001, APP);
        out.pair(1000, marker);
        out.pair(1040, finite(scale)?);
    }
    Ok(())
}

/// The scale named by `marker` in an entity's `groups` (`code`, `value` pairs,
/// its XDATA among them).
pub(super) fn read<'a>(groups: impl Iterator<Item = (i32, &'a str)>, marker: &str) -> Option<f64> {
    let mut section = groups
        .skip_while(|&(code, value)| !(code == 1001 && value.trim() == APP))
        .skip(1)
        .take_while(|&(code, _)| code != 1001)
        .skip_while(|&(code, value)| !(code == 1000 && value.trim() == marker));
    section.next()?;
    let (code, value) = section.next()?;
    let scale: f64 = value.trim().parse().ok()?;
    (code == 1040 && scale.is_finite() && scale > 0.0).then_some(scale)
}

/// The record of the drawing's switch.
pub(super) fn write_sizing(out: &mut Out, handle: u32, owner: u32, on: bool) {
    out.pair(0, "XRECORD");
    out.pair(5, hex(handle));
    out.pair(330, hex(owner));
    out.pair(100, "AcDbXrecord");
    out.pair(280, 1);
    out.pair(1, SIZING_TAG);
    out.pair(70, i32::from(on));
}

/// The switch an `XRECORD`'s groups hold, if they are ours.
pub(super) fn read_sizing<'a>(mut groups: impl Iterator<Item = (i32, &'a str)>) -> Option<bool> {
    groups.find(|&(code, value)| code == 1 && value.trim() == SIZING_TAG)?;
    match groups.next()? {
        (70, value) => value.trim().parse::<i32>().ok().map(|v| v != 0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::leader::Leader;
    use loricad_core::{
        DimStyle, Dimension, LayerId, MLeader, MLeaderStyle, MText, Point, SingleLineText,
        TextStyleId,
    };

    use super::*;
    use crate::dxf::{read::read as read_dxf, write2000::write as write_dxf};

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    /// One of each annotation and a line, all said to be sized at 1:50.
    fn drawing() -> Document {
        let mut doc = Document::default();
        let style = DimStyle {
            scale: 50.0,
            ..DimStyle::default()
        };
        let standard = TextStyleId::STANDARD;
        let note = MLeaderStyle {
            overall_scale: 50.0,
            ..MLeaderStyle::standard()
        };
        let mut masked = MText::new(p(0.0, 0.0), 125.0, "Masked", standard);
        masked.background = Some(loricad_core::mtext::MTextBackground {
            fill: loricad_core::mtext::BackgroundFill::Window,
            scale: 1.5,
        });
        let entities = [
            Entity::Text(Box::new(SingleLineText::new(
                p(0.0, 0.0),
                125.0,
                "A",
                standard,
            ))),
            Entity::MText(Box::new(masked)),
            Entity::Dimension(Box::new(Dimension::aligned(
                p(0.0, 0.0),
                p(1000.0, 0.0),
                p(0.0, 500.0),
                &style,
            ))),
            Entity::Leader(Box::new(Leader::new(
                vec![p(0.0, 0.0), p(900.0, 900.0)],
                125.0,
            ))),
            Entity::MLeader(Box::new(
                MLeader::build(&note, vec![p(0.0, 0.0), p(900.0, 900.0)], "N").unwrap(),
            )),
            Entity::Line {
                start: p(0.0, 0.0),
                end: p(1.0, 0.0),
            },
        ];
        for entity in entities {
            let attrs = Attributes {
                annotation_scale: Some(50.0),
                ..Attributes::on_layer(LayerId::DEFAULT)
            };
            doc.add_with(entity, attrs);
        }
        doc
    }

    #[test]
    fn every_annotation_keeps_its_scale_and_its_size() {
        let doc = drawing();
        let bytes = write_dxf(&doc).unwrap().bytes;
        let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
        assert_eq!(text.matches("1000\nZoneScale").count(), 5, "not the line");
        assert!(text.contains("AcDbRegAppTableRecord\n  2\nLORICAD"));
        let back = read_dxf(&bytes).unwrap().document;
        let kinds = |doc: &Document| -> Vec<_> {
            let objects = doc.objects().iter();
            objects.map(|o| o.entity.kind()).collect()
        };
        // The sheet every file has comes back with its viewport, after them.
        assert_eq!(kinds(&back)[..6], kinds(&doc));
        for (was, now) in doc.objects().iter().zip(back.objects()) {
            let want = is_annotation(&was.entity).then_some(50.0);
            assert_eq!(now.attrs.annotation_scale, want, "{:?}", now.entity.kind());
            match &now.entity {
                Entity::Text(t) => assert_eq!(t.placement.height, 125.0),
                Entity::MText(t) => {
                    assert_eq!(t.nominal_height, 125.0);
                    assert!(t.background.is_some(), "both sets of XDATA are read");
                }
                Entity::Dimension(d) => {
                    assert_eq!((d.style.scale, d.style.text_height), (50.0, 2.5))
                }
                Entity::MLeader(m) => assert_eq!(m.look.arrow_size, 125.0),
                _ => {}
            }
        }
    }

    #[test]
    fn a_viewport_keeps_the_scale_it_was_given_before_it_was_zoomed() {
        for given in [None, Some(0.02)] {
            let mut doc = Document::default();
            let (layout, first) = doc.add_new_layout("Plan", 297.0, 210.0);
            let mut vp = doc.viewport(first).unwrap().clone();
            (vp.scale, vp.given_scale) = (0.0229, given);
            doc.replace(first, Entity::Viewport(Box::new(vp)));
            let bytes = write_dxf(&doc).unwrap().bytes;
            let named = String::from_utf8_lossy(&bytes).contains(GIVEN_SCALE);
            assert_eq!(named, given.is_some());
            let back = read_dxf(&bytes).unwrap().document;
            assert!(doc.layout(layout).is_some());
            let (_, _, vp) = back.all_viewports().next().unwrap();
            assert_eq!(vp.given_scale, given);
            assert!((vp.scale - 0.0229).abs() < 1e-12);
        }
    }

    #[test]
    fn the_drawings_switch_survives_and_is_left_out_when_never_chosen() {
        for on in [None, Some(true), Some(false)] {
            let mut doc = Document::default();
            doc.set_zone_sizing(on);
            let bytes = write_dxf(&doc).unwrap().bytes;
            let named = String::from_utf8_lossy(&bytes).contains(SIZING_KEY);
            assert_eq!(named, on.is_some());
            assert_eq!(read_dxf(&bytes).unwrap().document.zone_sizing(), on);
        }
    }

    #[test]
    fn a_scale_that_is_not_ours_or_not_usable_is_none() {
        let ours = |value| [(1001, APP), (1000, ZONE_SCALE), (1040, value)];
        assert_eq!(read(ours("50.0").into_iter(), ZONE_SCALE), Some(50.0));
        assert_eq!(read(ours("0").into_iter(), ZONE_SCALE), None);
        assert_eq!(read(ours("x").into_iter(), ZONE_SCALE), None);
        let other = [(1001, "OTHER"), (1000, ZONE_SCALE), (1040, "50.0")];
        assert_eq!(read(other.into_iter(), ZONE_SCALE), None);
        assert_eq!(read([(40, "2.5")].into_iter(), ZONE_SCALE), None);
    }
}
