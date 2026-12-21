//! The multiline text a 2018 ATTRIB or ATTDEF embeds (AutoCAD's "Multiple
//! lines" mode). After the attribute's kind byte comes a whole MTEXT without
//! its type or handle: the common entity data, the MTEXT fields, the
//! annotative block that ends a 2018 MTEXT, then the attribute's own
//! annotative data. The attribute's tag and flags follow as usual.
//!
//! The layout is the one LibreDWG reads (`AcDbMTextObjectEmbedded_fields`
//! and `AcDbAttribute_annotative_fields` in its `dwg_spec_shared.h`),
//! checked against a drawing saved by AutoCAD 2018. Only the data and string
//! streams are read: the embedded handles (owner, layer, style...) come
//! after every handle the reader needs, and its own text style is the
//! attribute's.

use crate::bit::BitReader;
use crate::entities::Point3;
use crate::error::DwgError;
use crate::limits::{check, DwgLimits};
use crate::object::ObjectStreams;

/// What makes an attribute multiline (AutoCAD 2018's embedded text).
#[derive(Clone, Debug, PartialEq)]
pub struct DwgAttributeLines {
    /// The boundary width where lines wrap; 0 when they do not.
    pub width: f64,
    /// The value as multiline-text contents: `\P` new lines, formatting kept.
    pub contents: String,
}

/// What a multiline attribute's embedded text gives it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EmbeddedLines {
    /// Where the text hangs (the alignment point, for AutoCAD's own files).
    pub insertion: Point3,
    /// The boundary width; 0 when lines do not wrap.
    pub width: f64,
    /// The value, as multiline-text contents (`\P` new lines, formatting).
    pub contents: String,
}

/// Reads the embedded text, up to the attribute's tag.
pub(crate) fn read_embedded(
    s: &mut ObjectStreams<'_>,
    limits: &DwgLimits,
) -> Result<EmbeddedLines, DwgError> {
    skip_entity_data(&mut s.data)?;
    let d = &mut s.data;
    let insertion = d.bd3()?;
    d.bd3()?; // extrusion
    d.bd3()?; // direction
    let width = d.bd()?;
    d.bd()?; // box height
    d.bd()?; // height of the letters (the attribute's own)
    d.bs()?; // attachment
    d.bs()?; // flow
    d.bd()?; // extents height
    d.bd()?; // extents width
    let contents = s.text(limits.max_string_code_units)?;
    let d = &mut s.data;
    d.bs()?; // line spacing style
    d.bd()?; // line spacing
    d.bit()?; // unknown
    crate::text::read_background(s, limits)?;
    if s.data.bit()? {
        skip_columns(&mut s.data, limits)?;
    }
    skip_annotative(&mut s.data)?;
    Ok(EmbeddedLines {
        insertion,
        width,
        contents,
    })
}

/// The common entity data of the embedded MTEXT (2018 layout): mode,
/// reactors, colour, linetype scale and the flags of what the handle stream
/// holds for it.
fn skip_entity_data(d: &mut BitReader<'_>) -> Result<(), DwgError> {
    d.bb()?; // entity mode
    d.bl()?; // reactor count
    d.bit()?; // no extension dictionary
    d.bit()?; // design data (2013)
    d.bs()?; // colour
    d.bd()?; // linetype scale
    for _ in 0..3 {
        d.bb()?; // linetype, material and plot style flags
    }
    d.rc()?; // shadow flags
    for _ in 0..3 {
        d.bit()?; // full, face and edge visual styles
    }
    d.bs()?; // invisible
    d.rc()?; // lineweight
    Ok(())
}

/// The end of a 2018 MTEXT: its box again and the columns it is set in.
fn skip_columns(d: &mut BitReader<'_>, limits: &DwgLimits) -> Result<(), DwgError> {
    d.bs()?; // version
    d.bit()?; // default flag
    d.bl()?; // attachment
    d.bd3()?; // direction
    d.bd3()?; // insertion
    for _ in 0..4 {
        d.bd()?; // the box and the extents
    }
    let kind = d.bs()?;
    if kind == 0 || kind > 2 {
        return Ok(());
    }
    let heights = d.bl()?; // fragments (1) or column heights (2)
    d.bd()?; // column width
    d.bd()?; // gutter
    let auto_height = d.bit()?;
    d.bit()?; // flow reversed
    if kind == 2 && !auto_height {
        let count = u64::from(heights);
        check(
            d.stage(),
            "column heights",
            count,
            limits.max_collection_items,
        )?;
        for _ in 0..heights {
            d.bd()?;
        }
    }
    Ok(())
}

/// The attribute's annotative data: a size, then that many bytes and a flag.
fn skip_annotative(d: &mut BitReader<'_>) -> Result<(), DwgError> {
    let size = d.bs()?;
    if size > 0 {
        d.skip(u64::from(size) * 8)?;
        d.bs()?; // flag
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::attrib::{attribute, definition, read_attrib, AttribData};
    use crate::handles::DwgHandle;
    use crate::limits::DwgLimits;
    use crate::report::ImportReport;
    use crate::shapes::{DwgAttributeLines, Shape};
    use crate::testkit::{BitWriter, Buffers};
    use crate::version::DwgVersion;

    /// The common entity data of the embedded text, as AutoCAD 2018 writes
    /// it (37 bits).
    fn entity_data(d: &mut BitWriter) {
        d.bits(0, 2).bl(0).bit(true).bit(false).bs(256).bd(1.0);
        d.bits(3, 2).bits(3, 2).bits(0, 2).rc(0);
        d.bit(false).bit(false).bit(false).bs(0).rc(29);
    }

    /// The embedded text at `at`, `width` wide; `columns` is the column
    /// kind of the 2018 end (none when `None`), `annotative` its bytes.
    fn embedded(
        d: &mut BitWriter,
        at: [f64; 2],
        width: f64,
        columns: Option<u16>,
        annotative: u16,
    ) {
        entity_data(d);
        d.bd3([at[0], at[1], 0.0])
            .bd3([0.0, 0.0, 1.0])
            .bd3([1.0, 0.0, 0.0])
            .bd(width)
            .bd(0.0)
            .bd(3.5)
            .bs(5)
            .bs(5)
            .bd(16.5)
            .bd(44.5);
        d.bs(1).bd(1.0).bit(false).bl(0);
        d.bit(columns.is_some());
        if let Some(kind) = columns {
            d.bs(4).bit(true).bl(5);
            d.bd3([1.0, 0.0, 0.0]).bd3([at[0], at[1], 0.0]);
            d.bd(width).bd(0.0).bd(44.5).bd(16.5);
            d.bs(kind);
            if kind == 2 {
                d.bl(2).bd(20.0).bd(2.0).bit(false).bit(false);
                d.bd(10.0).bd(12.0);
            }
        }
        d.bs(annotative);
        for _ in 0..annotative {
            d.rc(0xAB);
        }
        if annotative > 0 {
            d.bs(1);
        }
    }

    /// A multiline ATTRIB (kind 2) or ATTDEF (kind 4), centred in the
    /// middle of (-95, 19) when `aligned`, else left on the baseline with no
    /// alignment point stored.
    fn streams(kind: u8, aligned: bool, columns: Option<u16>, annotative: u16) -> Buffers {
        let mut d = BitWriter::new();
        if aligned {
            d.rc(0x3F & !0x02)
                .rd2([-100.95, 17.25])
                .dd_full(-95.0)
                .dd_full(19.0);
        } else {
            d.rc(0xFF).rd2([-100.95, 17.25]);
        }
        d.extrusion([0.0, 0.0, 1.0]).thickness(0.0).rd(3.5);
        if aligned {
            d.bs(1).bs(2);
        }
        d.rc(0).rc(kind);
        embedded(&mut d, [-95.0, 19.0], 48.0, columns, annotative);
        d.bs(0).rc(0).bit(true);
        let mut strings = BitWriter::new();
        strings.text("").text("Ceci est\\Pun titre").text("TITRE");
        if kind == 4 {
            strings.text("Titre");
        }
        let mut handles = BitWriter::new();
        handles.handle(5, 0x11);
        Buffers::new(&d, &strings, &handles)
    }

    fn read(b: &Buffers, definition: bool) -> AttribData {
        read_attrib(
            &mut b.streams(),
            DwgHandle(0x40),
            DwgVersion::R2018,
            &DwgLimits::default(),
            definition,
        )
        .unwrap()
    }

    fn report() -> ImportReport {
        ImportReport::new(DwgVersion::R2018)
    }

    fn title() -> DwgAttributeLines {
        DwgAttributeLines {
            width: 48.0,
            contents: "Ceci est\\Pun titre".into(),
        }
    }

    #[test]
    fn autocad_s_multiline_attribute_holds_its_value_and_box() {
        let a = read(&streams(2, true, Some(0), 0), false);
        assert_eq!((a.tag.as_str(), a.lock_position), ("TITRE", true));
        let r = attribute(&a, false, &mut report()).unwrap();
        assert_eq!(r.lines, Some(title()));
        let Shape::Text {
            at,
            horizontal,
            vertical,
            ..
        } = r.text
        else {
            panic!("text")
        };
        assert_eq!((at, horizontal, vertical), ([-95.0, 19.0], 1, 2));
    }

    #[test]
    fn a_definition_takes_its_default_and_prompt() {
        let a = read(&streams(4, true, Some(0), 0), true);
        let Ok(Shape::AttributeDefinition {
            tag, prompt, lines, ..
        }) = definition(&a, &mut report())
        else {
            panic!("a definition")
        };
        assert_eq!((tag.as_str(), prompt.as_str()), ("TITRE", "Titre"));
        assert_eq!(lines, Some(title()));
    }

    #[test]
    fn left_on_the_baseline_it_hangs_from_the_embedded_insertion() {
        let a = read(&streams(2, false, None, 0), false);
        let r = attribute(&a, false, &mut report()).unwrap();
        let Shape::Text { at, .. } = r.text else {
            panic!("text")
        };
        assert_eq!(at, [-95.0, 19.0]);
    }

    #[test]
    fn columns_and_annotative_data_are_passed_over_to_the_tag() {
        let a = read(&streams(2, true, Some(2), 3), false);
        assert_eq!((a.tag.as_str(), a.lock_position), ("TITRE", true));
        assert_eq!(a.lines.map(|l| l.width), Some(48.0));
    }

    #[test]
    fn a_negative_width_is_refused() {
        let mut a = read(&streams(2, true, Some(0), 0), false);
        if let Some(l) = a.lines.as_mut() {
            l.width = -1.0;
        }
        assert!(attribute(&a, false, &mut report()).is_err());
    }
}
