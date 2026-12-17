//! DIMSTYLE table records (Open Design Specification §20.4.61): a dimension
//! style's name and its variables, from R14 on. The variables come out as
//! DXF writes them, a group code and a value each, so the importer can share
//! one table of variables between DXF and DWG.
//!
//! The field order was checked against two other readers, LibreDWG's
//! `dwg.spec` and acadrust's `read_dimstyle`, which agree.

use std::collections::BTreeMap;

use crate::common::read_table_color;
use crate::error::DwgError;
use crate::handles::DwgHandle;
use crate::limits::DwgLimits;
use crate::object::ObjectStreams;
use crate::pass::Pass;
use crate::report::{ImportReport, Skipped};
use crate::tables::{next_handle, skip_record_flags, BlockData};
use crate::version::DwgVersion;

/// A dimension style variable's value, as its DXF group carries it.
#[derive(Clone, Debug, PartialEq)]
pub enum DimValue {
    Real(f64),
    Int(i64),
    Text(String),
}

/// A dimension style record.
#[derive(Clone, Debug, PartialEq)]
pub struct DwgDimStyle {
    pub handle: DwgHandle,
    pub name: String,
    /// Every variable read, as (DXF group code, value), in the record's
    /// order. Colours are their colour index.
    pub vars: Vec<(i32, DimValue)>,
    /// `DIMTXSTY`: the handle of a text style record.
    pub text_style: Option<DwgHandle>,
    /// The arrowheads `DIMBLK`, `DIMBLK1` and `DIMBLK2`: from R2000 the names
    /// of their blocks (`_Open`, `_ArchTick`...), before it the names the
    /// record stores (`OPEN`...); `None` for the closed filled arrowhead,
    /// which has no block.
    pub arrows: [Option<String>; 3],
}

/// A record as decoded, before its arrowhead handles are named.
pub(crate) struct DimStyleData {
    pub(crate) style: DwgDimStyle,
    pub(crate) arrows: [Option<DwgHandle>; 3],
}

/// Collects one variable after another under its DXF code.
struct Vars<'s, 'a> {
    s: &'s mut ObjectStreams<'a>,
    limits: &'s DwgLimits,
    out: Vec<(i32, DimValue)>,
}

impl Vars<'_, '_> {
    fn reals(&mut self, codes: &[i32]) -> Result<(), DwgError> {
        for &code in codes {
            let v = self.s.data.bd()?;
            self.out.push((code, DimValue::Real(v)));
        }
        Ok(())
    }

    fn shorts(&mut self, codes: &[i32]) -> Result<(), DwgError> {
        for &code in codes {
            let v = self.s.data.bs()? as i16;
            self.out.push((code, DimValue::Int(i64::from(v))));
        }
        Ok(())
    }

    fn bytes(&mut self, codes: &[i32]) -> Result<(), DwgError> {
        for &code in codes {
            let v = self.s.data.rc()?;
            self.out.push((code, DimValue::Int(i64::from(v))));
        }
        Ok(())
    }

    fn bits(&mut self, codes: &[i32]) -> Result<(), DwgError> {
        for &code in codes {
            let v = self.s.data.bit()?;
            self.out.push((code, DimValue::Int(i64::from(v))));
        }
        Ok(())
    }

    fn texts(&mut self, codes: &[i32]) -> Result<(), DwgError> {
        for &code in codes {
            let v = self.s.text(self.limits.max_string_code_units)?;
            self.out.push((code, DimValue::Text(v)));
        }
        Ok(())
    }

    fn colors(&mut self, codes: &[i32]) -> Result<(), DwgError> {
        for &code in codes {
            let c = read_table_color(self.s, self.limits)?;
            // From R2004 the index is in the packed colour.
            let index = match c.packed >> 24 {
                0xC0 => 256,
                0xC1 => 0,
                0xC3 => i64::from(c.packed as u8),
                _ => i64::from(c.index),
            };
            self.out.push((code, DimValue::Int(index)));
        }
        Ok(())
    }
}

/// The variables of R2000 and later, in the data stream except the texts
/// (in the string stream from R2007).
fn read_r2000(v: &mut Vars<'_, '_>) -> Result<(), DwgError> {
    let since_2007 = v.s.version().has_string_stream();
    let since_2010 = v.s.version() >= DwgVersion::R2010;
    v.texts(&[3, 4])?; // DIMPOST, DIMAPOST
    v.reals(&[40, 41, 42, 43, 44, 45, 46, 47, 48])?; // DIMSCALE .. DIMTM
    if since_2007 {
        v.reals(&[49, 50])?; // DIMFXL, DIMJOGANG
        v.shorts(&[69])?; // DIMTFILL
        v.colors(&[70])?; // DIMTFILLCLR
    }
    v.bits(&[71, 72, 73, 74, 75, 76])?; // DIMTOL, DIMLIM, DIMTIH, DIMTOH, DIMSE1, DIMSE2
    v.shorts(&[77, 78, 79])?; // DIMTAD, DIMZIN, DIMAZIN
    if since_2007 {
        v.shorts(&[90])?; // DIMARCSYM
    }
    // DIMTXT, DIMCEN, DIMTSZ, DIMALTF, DIMLFAC, DIMTVP, DIMTFAC, DIMGAP, DIMALTRND
    v.reals(&[140, 141, 142, 143, 144, 145, 146, 147, 148])?;
    v.bits(&[170])?; // DIMALT
    v.shorts(&[171])?; // DIMALTD
    v.bits(&[172, 173, 174, 175])?; // DIMTOFL, DIMSAH, DIMTIX, DIMSOXD
    v.colors(&[176, 177, 178])?; // DIMCLRD, DIMCLRE, DIMCLRT
                                 // DIMADEC, DIMDEC, DIMTDEC, DIMALTU, DIMALTTD, DIMAUNIT, DIMFRAC,
                                 // DIMLUNIT, DIMDSEP, DIMTMOVE, DIMJUST
    v.shorts(&[179, 271, 272, 273, 274, 275, 276, 277, 278, 279, 280])?;
    v.bits(&[281, 282])?; // DIMSD1, DIMSD2
    v.shorts(&[283, 284, 285, 286])?; // DIMTOLJ, DIMTZIN, DIMALTZ, DIMALTTZ
    v.bits(&[288])?; // DIMUPT
    v.shorts(&[289])?; // DIMATFIT
    if since_2007 {
        v.bits(&[290])?; // DIMFXLON
    }
    if since_2010 {
        v.bits(&[294])?; // DIMTXTDIRECTION
                         // DIMALTMZF, DIMALTMZS, DIMMZF and DIMMZS have no DXF code.
        let max = v.limits.max_string_code_units;
        v.s.data.bd()?;
        v.s.text(max)?;
        v.s.data.bd()?;
        v.s.text(max)?;
    }
    v.shorts(&[371, 372])?; // DIMLWD, DIMLWE
    Ok(())
}

/// `DIMFIT` (before R2000) as `DIMATFIT` and `DIMTMOVE`, as AutoCAD converts
/// it.
pub(crate) fn r14_fit(fit: i64) -> [(i32, DimValue); 2] {
    let moves = fit.saturating_sub(3).max(0);
    [
        (289, DimValue::Int(fit.min(3))),
        (279, DimValue::Int(moves)),
    ]
}

/// `DIMUNIT` (before R2000) as `DIMLUNIT`.
pub(crate) fn r14_unit(unit: i64) -> (i32, DimValue) {
    let unit = match unit {
        4 | 6 => 4,
        5 | 7 => 5,
        8 => 6,
        u => u,
    };
    (277, DimValue::Int(unit))
}

/// The variables of R13 and R14, in another order and with some as bytes.
/// The arrowheads are names (returned), not handles. `DIMFIT` and `DIMUNIT`
/// come out as the R2000 variables that replaced them (see [`r14_fit`] and
/// [`r14_unit`]).
fn read_r14(v: &mut Vars<'_, '_>) -> Result<[Option<String>; 3], DwgError> {
    // DIMTOL, DIMLIM, DIMTIH, DIMTOH, DIMSE1, DIMSE2, DIMALT, DIMTOFL,
    // DIMSAH, DIMTIX, DIMSOXD
    v.bits(&[71, 72, 73, 74, 75, 76, 170, 172, 173, 174, 175])?;
    v.bytes(&[171, 78])?; // DIMALTD, DIMZIN
    v.bits(&[281, 282])?; // DIMSD1, DIMSD2
    v.bytes(&[283, 280])?; // DIMTOLJ, DIMJUST
    let fit = v.s.data.rc()?;
    v.out.extend(r14_fit(i64::from(fit)));
    v.bits(&[288])?; // DIMUPT
    v.bytes(&[284, 285, 286, 77])?; // DIMTZIN, DIMALTZ, DIMALTTZ, DIMTAD
    let unit = v.s.data.bs()?;
    v.out.push(r14_unit(i64::from(unit)));
    v.shorts(&[275, 271, 272, 273, 274])?; // DIMAUNIT, DIMDEC, DIMTDEC, DIMALTU, DIMALTTD
    v.reals(&[40, 41, 42, 43, 44, 45, 46, 47, 48])?; // DIMSCALE .. DIMTM
                                                     // DIMTXT, DIMCEN, DIMTSZ, DIMALTF, DIMLFAC, DIMTVP, DIMTFAC, DIMGAP
    v.reals(&[140, 141, 142, 143, 144, 145, 146, 147])?;
    v.texts(&[3, 4])?; // DIMPOST, DIMAPOST
    let max = v.limits.max_string_code_units;
    let mut arrows: [Option<String>; 3] = Default::default();
    for arrow in &mut arrows {
        let name = v.s.text(max)?;
        *arrow = Some(name).filter(|n| !n.trim().is_empty());
    }
    v.colors(&[176, 177, 178])?; // DIMCLRD, DIMCLRE, DIMCLRT
    Ok(arrows)
}

/// DIMSTYLE: after the name and the xref flags, the variables, a flag bit,
/// then the handles: the xref block, `DIMTXSTY` and, from R2000, the leader
/// arrowhead, `DIMBLK`, `DIMBLK1` and `DIMBLK2` (from R2007 three linetypes
/// follow, not read).
pub(crate) fn read_dimstyle(
    s: &mut ObjectStreams<'_>,
    handle: DwgHandle,
    limits: &DwgLimits,
) -> Result<DimStyleData, DwgError> {
    let name = s.text(limits.max_string_code_units)?;
    skip_record_flags(s)?;
    let before_2000 = s.version() < DwgVersion::R2000;
    let mut v = Vars {
        s,
        limits,
        out: Vec::new(),
    };
    let names = if before_2000 {
        read_r14(&mut v)?
    } else {
        read_r2000(&mut v)?;
        Default::default()
    };
    let vars = v.out;
    s.data.bit()?; // bit 0 of the flags (70)
    next_handle(s, handle, limits)?; // the external reference block
    let text_style = next_handle(s, handle, limits)?;
    let mut arrows = [None; 3];
    if !before_2000 {
        next_handle(s, handle, limits)?; // DIMLDRBLK
        for arrow in &mut arrows {
            *arrow = next_handle(s, handle, limits)?;
        }
    }
    Ok(DimStyleData {
        style: DwgDimStyle {
            handle,
            name,
            vars,
            text_style,
            arrows: names,
        },
        arrows,
    })
}

/// Reads a style into the pass. One that does not read is left out and
/// counted; its dimensions use Standard.
pub(crate) fn store(
    s: &mut ObjectStreams<'_>,
    handle: DwgHandle,
    limits: &DwgLimits,
    pass: &mut Pass,
) {
    match read_dimstyle(s, handle, limits) {
        Ok(style) => {
            pass.dim_styles.insert(handle, style);
        }
        Err(_) => pass.unread_dim_styles += 1,
    }
}

/// Puts the styles that did not read in the report.
pub(crate) fn count_unread(pass: &Pass, report: &mut ImportReport) {
    for _ in 0..pass.unread_dim_styles {
        report.skip(Skipped::Unsupported("DIMSTYLE (unreadable)".into()));
    }
}

/// The styles in handle order, each arrowhead named after its block.
pub(crate) fn finish(
    styles: &BTreeMap<DwgHandle, DimStyleData>,
    blocks: &BTreeMap<DwgHandle, BlockData>,
) -> Vec<DwgDimStyle> {
    styles
        .values()
        .map(|d| {
            let mut style = d.style.clone();
            for (name, handle) in style.arrows.iter_mut().zip(d.arrows) {
                if let Some(h) = handle {
                    *name = blocks.get(&h).map(|b| b.name.clone());
                }
            }
            style
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_style_that_does_not_read_is_counted() {
        let empty = BitWriter::new();
        let b = Buffers::new(&empty, &empty, &empty);
        let mut pass = Pass::default();
        store(
            &mut b.streams(),
            DwgHandle(0x21),
            &DwgLimits::default(),
            &mut pass,
        );
        assert!(pass.dim_styles.is_empty());
        let mut report = ImportReport::new(DwgVersion::R2010);
        count_unread(&pass, &mut report);
        let name = Skipped::Unsupported("DIMSTYLE (unreadable)".into());
        assert_eq!(report.skipped.get(&name), Some(&1));
    }
    use crate::testkit::{BitWriter, Buffers};

    const BASE: DwgHandle = DwgHandle(0x40);

    /// A record with ISO-25's sizes: texts go to `text`, so the caller picks
    /// the string stream (R2007 on) or the data (before).
    fn fields(
        data: &mut BitWriter,
        text: &mut dyn FnMut(&mut BitWriter, &str),
        since_2007: bool,
        since_2010: bool,
    ) {
        text(data, "<> mm"); // DIMPOST
        text(data, ""); // DIMAPOST
        for v in [50.0, 2.5, 0.625, 3.75, 1.25, 0.0, 0.0, 0.1, 0.2] {
            data.bd(v);
        }
        if since_2007 {
            data.bd(0.0).bd(0.785).bs(2).bs(0).bl(0xC300_0002).rc(0);
        }
        for b in [true, false, false, false, false, true] {
            data.bit(b);
        }
        data.bs(1).bs(8).bs(0);
        if since_2007 {
            data.bs(0);
        }
        for v in [2.5, 2.5, 0.0, 0.03937, 1.0, 0.0, 1.0, -0.625, 0.0] {
            data.bd(v);
        }
        data.bit(false)
            .bs(2)
            .bit(true)
            .bit(false)
            .bit(false)
            .bit(false);
        for _ in 0..3 {
            data.bs(256).bl(0).rc(0); // from R2004 a true colour and flags
        }
        for v in [0, 2, 2, 2, 2, 0, 0, 2, 44, 0, 0] {
            data.bs(v);
        }
        data.bit(false)
            .bit(false)
            .bs(1)
            .bs(0)
            .bs(0)
            .bs(0)
            .bit(false)
            .bs(3);
        if since_2007 {
            data.bit(true);
        }
        if since_2010 {
            data.bit(false).bd(100.0);
            text(data, "");
            data.bd(100.0);
            text(data, "");
        }
        data.bs(0xFFFE).bs(0xFFFE).bit(false);
    }

    fn handles(since_2007: bool) -> BitWriter {
        let mut h = BitWriter::new();
        h.handle(5, 0)
            .handle(5, 0x11)
            .handle(5, 0)
            .handle(5, 0x30)
            .handle(5, 0)
            .handle(5, 0x31);
        if since_2007 {
            h.handle(5, 0).handle(5, 0).handle(5, 0);
        }
        h
    }

    fn var(style: &DwgDimStyle, code: i32) -> &DimValue {
        &style.vars.iter().find(|(c, _)| *c == code).unwrap().1
    }

    fn check(d: &DimStyleData) {
        let style = &d.style;
        assert_eq!(style.name, "Plans");
        assert_eq!(var(style, 3), &DimValue::Text("<> mm".to_owned()));
        assert_eq!(var(style, 40), &DimValue::Real(50.0));
        assert_eq!(var(style, 140), &DimValue::Real(2.5));
        assert_eq!(var(style, 147), &DimValue::Real(-0.625));
        assert_eq!(var(style, 71), &DimValue::Int(1));
        assert_eq!(var(style, 77), &DimValue::Int(1));
        assert_eq!(var(style, 172), &DimValue::Int(1));
        assert_eq!(var(style, 176), &DimValue::Int(256));
        assert_eq!(var(style, 278), &DimValue::Int(44));
        assert_eq!(var(style, 289), &DimValue::Int(3));
        assert_eq!(var(style, 371), &DimValue::Int(-2));
        assert_eq!(style.text_style, Some(DwgHandle(0x11)));
        assert_eq!(
            d.arrows,
            [Some(DwgHandle(0x30)), None, Some(DwgHandle(0x31))]
        );
    }

    #[test]
    fn a_dimension_style_of_r2010() {
        let mut data = BitWriter::new();
        let mut strings = BitWriter::new();
        strings.text("Plans");
        data.bs(0); // the xref index
        let mut texts = Vec::new();
        fields(&mut data, &mut |_, t| texts.push(t.to_owned()), true, true);
        for t in &texts {
            strings.text(t);
        }
        let b = Buffers::new(&data, &strings, &handles(true));
        let d = read_dimstyle(&mut b.streams(), BASE, &DwgLimits::default()).unwrap();
        check(&d);
        assert_eq!(var(&d.style, 70), &DimValue::Int(2));
        assert_eq!(var(&d.style, 90), &DimValue::Int(0));
        assert_eq!(var(&d.style, 290), &DimValue::Int(1));
    }

    #[test]
    fn a_dimension_style_of_r2004_has_no_r2007_variables() {
        let mut data = BitWriter::new();
        data.code_page_text(b"Plans").bit(false).bs(0).bit(false);
        fields(
            &mut data,
            &mut |d, t| {
                d.code_page_text(t.as_bytes());
            },
            false,
            false,
        );
        let b = Buffers::new(&data, &BitWriter::new(), &handles(false));
        let d = read_dimstyle(&mut b.streams_2004(), BASE, &DwgLimits::default()).unwrap();
        check(&d);
        assert!(d
            .style
            .vars
            .iter()
            .all(|(c, _)| !matches!(c, 49 | 50 | 69 | 70 | 90 | 290 | 294)));
    }

    #[test]
    fn arrowheads_are_named_after_their_blocks() {
        let mut data = BitWriter::new();
        let mut strings = BitWriter::new();
        strings.text("Plans");
        data.bs(0);
        let mut texts = Vec::new();
        fields(&mut data, &mut |_, t| texts.push(t.to_owned()), true, true);
        for t in &texts {
            strings.text(t);
        }
        let b = Buffers::new(&data, &strings, &handles(true));
        let d = read_dimstyle(&mut b.streams(), BASE, &DwgLimits::default()).unwrap();
        let block = |name: &str| BlockData {
            name: name.to_owned(),
            anonymous: false,
            is_xref: false,
            overlaid: false,
            unloaded: false,
            path: String::new(),
            base: [0.0; 3],
            description: String::new(),
            entities: Vec::new(),
            layout: None,
        };
        let blocks = BTreeMap::from([
            (DwgHandle(0x30), block("_Oblique")),
            (DwgHandle(0x31), block("_Open")),
        ]);
        let styles = finish(&BTreeMap::from([(BASE, d)]), &blocks);
        assert_eq!(
            styles[0].arrows,
            [Some("_Oblique".to_owned()), None, Some("_Open".to_owned())]
        );
    }

    #[test]
    fn a_dimension_style_of_r14_with_its_old_variables() {
        let mut data = BitWriter::new();
        data.code_page_text(b"Plans").bit(false).bs(0).bit(false);
        for b in [
            true, false, true, true, false, true, false, true, false, false, false,
        ] {
            data.bit(b);
        }
        data.rc(2).rc(8).bit(false).bit(false).rc(1).rc(0);
        data.rc(4); // DIMFIT: text and leader
        data.bit(false).rc(0).rc(0).rc(0).rc(1);
        data.bs(6); // DIMUNIT: architectural
        data.bs(0).bs(2).bs(2).bs(2).bs(2);
        for v in [50.0, 2.5, 0.625, 3.75, 1.25, 0.0, 0.0, 0.1, 0.2] {
            data.bd(v);
        }
        for v in [2.5, 2.5, 0.0, 25.4, 1.0, 0.0, 1.0, 0.625] {
            data.bd(v);
        }
        for text in ["<> mm", "", "OPEN", "", ""] {
            data.code_page_text(text.as_bytes());
        }
        data.bs(256).bs(256).bs(256).bit(false);
        let mut handles = BitWriter::new();
        handles.handle(5, 0).handle(5, 0x11);
        let b = Buffers::new(&data, &BitWriter::new(), &handles);
        let d = read_dimstyle(
            &mut b.streams_of(DwgVersion::R14),
            BASE,
            &DwgLimits::default(),
        )
        .unwrap();
        let style = &d.style;
        assert_eq!(var(style, 71), &DimValue::Int(1));
        assert_eq!(var(style, 172), &DimValue::Int(1));
        assert_eq!(var(style, 171), &DimValue::Int(2));
        assert_eq!(var(style, 77), &DimValue::Int(1));
        assert_eq!(
            (var(style, 289), var(style, 279)),
            (&DimValue::Int(3), &DimValue::Int(1))
        );
        assert_eq!(var(style, 277), &DimValue::Int(4));
        assert_eq!(var(style, 40), &DimValue::Real(50.0));
        assert_eq!(var(style, 147), &DimValue::Real(0.625));
        assert_eq!(var(style, 3), &DimValue::Text("<> mm".to_owned()));
        assert_eq!(style.text_style, Some(DwgHandle(0x11)));
        let styles = finish(&BTreeMap::from([(BASE, d)]), &BTreeMap::new());
        assert_eq!(styles[0].arrows, [Some("OPEN".to_owned()), None, None]);
    }
}
