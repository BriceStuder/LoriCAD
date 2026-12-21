//! `AcDb:Header`: the drawing's system variables (Open Design Specification
//! chapter 9). Before R2007 they are one stream, text and handles included,
//! ending in four unknown shorts and padding to a byte.
//!
//! The variables are a long fixed sequence, so the only way to reach a late
//! one such as `INSUNITS` is to read every one before it. Everything is read
//! and the data and string streams must end exactly where the last field
//! does, which is the check that no field was misread. Three places differ
//! from the specification's list: the four trailing unknown shorts ("type 5/6
//! files") are absent in R2010 and later, the handle stream ends in random
//! fill, and the string stream holds one more (empty) text than the list has
//! TV fields, somewhere before the GUIDs.
//!
//! R14 keeps a dozen variables that R2000 moved to the registry (BLIPMODE,
//! ATTDIA, OSMODE...), stores its dimension variables in an older order (see
//! `header/r14.rs`), and has nothing after the named objects dictionary but the
//! space blocks and the special linetypes: no INSUNITS.

use crate::bit::BitReader;
use crate::error::{DwgError, DwgErrorKind, DwgStage};
use crate::framed::{frame, HEADER_END, HEADER_START};
use crate::handles::DwgHandle;
use crate::limits::DwgLimits;
use crate::object::{split_streams, Format};
use crate::version::DwgVersion;

mod r14;
use r14::read_r14_dim_vars;

/// The system variables the importer uses.
#[derive(Clone, Debug, PartialEq)]
pub struct DwgHeader {
    /// `LUNITS`: 1 scientific, 2 decimal, 3 engineering, 4 architectural, 5 fractional.
    pub linear_units: u16,
    /// `LUPREC`: decimal places of linear units.
    pub linear_precision: u16,
    /// `AUNITS`: 0 decimal degrees, 1 degrees/minutes/seconds, 2 gradians, 3 radians, 4 surveyor's.
    pub angular_units: u16,
    pub angular_precision: u16,
    /// `ANGBASE`: the zero direction, in radians.
    pub angle_base: f64,
    /// `ANGDIR`: angles run clockwise.
    pub angles_clockwise: bool,
    /// `INSUNITS`: the units of inserted drawings (0 unitless, 1 inches, 4 millimetres, ...).
    pub insert_units: u16,
    pub linetype_scale: f64,
    /// `TILEMODE`: model space is current (the paper-space tab is not).
    pub model_space_current: bool,
    /// `CLAYER`, `*MODEL_SPACE` and `*PAPER_SPACE`.
    pub current_layer: Option<DwgHandle>,
    pub model_space: Option<DwgHandle>,
    pub paper_space: Option<DwgHandle>,
    pub group_dictionary: Option<DwgHandle>,
    pub named_objects: Option<DwgHandle>,
    /// `HANDSEED`: the next handle AutoCAD would assign.
    pub handle_seed: DwgHandle,
    /// Model space's current UCS: `UCSORG`, `UCSXDIR` and `UCSYDIR`, in WCS.
    pub model_ucs: [[f64; 3]; 3],
    /// `PLIMMIN` and `PLIMMAX`: the corners of the paper space's limits.
    pub paper_limits: [[f64; 2]; 2],
}

/// A space's UCS (origin, X and Y directions) and the corners of its limits.
type SpaceSettings = ([[f64; 3]; 3], [[f64; 2]; 2]);

/// Before R2007 the header is one stream: text and handles sit among the data.
struct Streams<'a, 'b> {
    data: BitReader<'a>,
    strings: BitReader<'a>,
    handles: BitReader<'a>,
    format: Format,
    limits: &'b DwgLimits,
}

impl Streams<'_, '_> {
    fn merged(&self) -> bool {
        !self.format.version.has_string_stream()
    }

    fn bds(&mut self, n: usize) -> Result<(), DwgError> {
        (0..n).try_for_each(|_| self.data.bd().map(drop))
    }

    fn bools(&mut self, n: usize) -> Result<(), DwgError> {
        (0..n).try_for_each(|_| self.data.bit().map(drop))
    }

    fn shorts(&mut self, n: usize) -> Result<(), DwgError> {
        (0..n).try_for_each(|_| self.data.bs().map(drop))
    }

    fn longs(&mut self, n: usize) -> Result<(), DwgError> {
        (0..n).try_for_each(|_| self.data.bl().map(drop))
    }

    fn bytes(&mut self, n: usize) -> Result<(), DwgError> {
        (0..n).try_for_each(|_| self.data.rc().map(drop))
    }

    fn texts(&mut self, n: usize) -> Result<(), DwgError> {
        let max = self.limits.max_string_code_units;
        for _ in 0..n {
            if self.merged() {
                self.data.code_page_text(max, self.format.codepage)?;
            } else {
                self.strings.text(max)?;
            }
        }
        Ok(())
    }

    /// Colours as the tables store them (CMC): index, packed value, flags,
    /// and a name and a book name when the flags say so. Before R2004 only
    /// the index.
    fn colors(&mut self, n: usize) -> Result<(), DwgError> {
        for _ in 0..n {
            self.data.bs()?;
            if self.format.version < DwgVersion::R2004 {
                continue;
            }
            self.data.bl()?;
            let flags = self.data.rc()?;
            self.texts(usize::from(flags & 1) + usize::from(flags >> 1 & 1))?;
        }
        Ok(())
    }

    /// A handle from the handle stream; null is `None`.
    fn handle(&mut self) -> Result<Option<DwgHandle>, DwgError> {
        let max = self.limits.max_handle_bytes;
        let source = if self.merged() {
            &mut self.data
        } else {
            &mut self.handles
        };
        let reference = source.handle(max)?;
        reference
            .resolve(DwgHandle(0))
            .map_err(|e| e.at(source.position()))
    }

    fn handles(&mut self, n: usize) -> Result<(), DwgError> {
        (0..n).try_for_each(|_| self.handle().map(drop))
    }

    /// The nine point and view settings that repeat for model and paper space.
    /// Returns the space's UCS (its origin and X and Y directions) and limits.
    fn space_settings(&mut self, paper: bool) -> Result<SpaceSettings, DwgError> {
        let r14 = self.format.version < DwgVersion::R2000;
        if paper && !r14 {
            self.bds(1)?; // PSVPSCALE
        }
        self.bds(3 * 3)?; // INSBASE, EXTMIN, EXTMAX
        let limits = [self.data.rd2()?, self.data.rd2()?]; // LIMMIN, LIMMAX
        self.bds(1)?; // ELEVATION
        let mut ucs = [[0.0; 3]; 3]; // UCSORG, UCSXDIR, UCSYDIR
        for value in ucs.iter_mut().flatten() {
            *value = self.data.bd()?;
        }
        self.handles(1)?; // UCSNAME
        if r14 {
            return Ok((ucs, limits));
        }
        self.handles(1)?; // (P)UCSORTHOREF
        self.shorts(1)?; // (P)UCSORTHOVIEW
        self.handles(1)?; // (P)UCSBASE
        self.bds(6 * 3)?; // the six orthographic origins
        Ok((ucs, limits))
    }
}

/// Reads the decompressed `AcDb:Header` section.
pub(crate) fn parse_header(
    section: &[u8],
    format: Format,
    limits: &DwgLimits,
) -> Result<DwgHeader, DwgError> {
    let stage = DwgStage::Header;
    let version = format.version;
    let sentinels = (&HEADER_START, &HEADER_END);
    let region = frame(section, version, sentinels, stage, "AcDb:Header")?;
    let invalid = || DwgError::new(DwgErrorKind::InvalidObject, stage);
    let mut s = if version.has_string_stream() {
        // The region opens with the bit count where the handle stream starts.
        let total = region.len() as u64 * 8;
        let first = region.get(..4).ok_or_else(invalid)?;
        let used = u64::from(u32::from_le_bytes([first[0], first[1], first[2], first[3]]));
        let handle_bits = total.checked_sub(used).ok_or_else(invalid)?;
        let mut split = split_streams(region, handle_bits, stage, format)?;
        split.data.skip(32)?;
        Streams {
            data: split.data,
            strings: split.strings,
            handles: split.handles,
            format,
            limits,
        }
    } else {
        let data = BitReader::new(region, stage);
        let empty = data.window(0, 0)?;
        Streams {
            data,
            strings: empty.clone(),
            handles: empty,
            format,
            limits,
        }
    };
    // Fields that R2004, R2007 and R2010 added.
    let since_2004 = version >= DwgVersion::R2004;
    let since_2007 = version > DwgVersion::R2004;
    let since_2010 = version >= DwgVersion::R2010;
    // Variables R14 kept in the drawing and R2000 moved to the registry.
    let r14 = version < DwgVersion::R2000;

    if version >= DwgVersion::R2013 {
        s.data.bll()?; // REQUIREDVERSIONS
    }
    s.bds(4)?;
    s.texts(4)?;
    s.longs(2)?;
    s.shorts(usize::from(r14))?; // an unknown short
    if !since_2004 {
        s.handles(1)?; // the current viewport's entity header
    }
    // DIMASO .. LIMCHECK (9), in R14 also DIMSAV and BLIPMODE, from R2004 an
    // undocumented bit, USRTIMER, SKPOLY.
    s.bools(9 + 2 * usize::from(r14) + usize::from(since_2004) + 1 + 1)?;
    let angles_clockwise = s.data.bit()?; // ANGDIR
                                          // SPLFRAME, in R14 ATTREQ and ATTDIA, MIRRTEXT, WORLDVIEW, in R14 WIREFRAME
    s.bools(3 + 3 * usize::from(r14))?;
    let model_space_current = s.data.bit()?; // TILEMODE
                                             // PLIMCHECK, VISRETAIN, in R14 DELOBJ, DISPSILH, PELLIPSE
    s.bools(2 + usize::from(r14) + 2)?;
    s.shorts(2 + usize::from(r14))?; // PROXYGRAPHICS, in R14 DRAGMODE, TREEDEPTH
    let linear_units = s.data.bs()?;
    let linear_precision = s.data.bs()?;
    let angular_units = s.data.bs()?;
    let angular_precision = s.data.bs()?;
    // In R14 OSMODE, ATTMODE, in R14 COORDS, PDMODE, in R14 PICKSTYLE
    s.shorts(2 + 3 * usize::from(r14))?;
    s.longs(3 * usize::from(since_2004))?;
    s.shorts(5 + 14)?; // USERI1-5, SPLINESEGS .. TEXTQLTY
    let linetype_scale = s.data.bd()?;
    s.bds(2 + 3)?; // TEXTSIZE, TRACEWID, SKETCHINC, FILLETRAD, THICKNESS
    let angle_base = s.data.bd()?;
    s.bds(2 + 5 + 4 + 3)?; // PDSIZE, PLINEWID, USERR1-5, CHAMFERA-D, FACETRES, CMLSCALE, CELTSCALE
    if !since_2007 {
        s.texts(1)?; // MENU (from R2007 among the other strings)
    }
    // TDCREATE, TDUPDATE, from R2004 three unknown longs, TDINDWG, TDUSRTIMER
    s.longs(4 + 3 * usize::from(since_2004) + 4)?;
    s.colors(1)?; // CECOLOR
    let handle_seed = DwgHandle(s.data.handle(limits.max_handle_bytes)?.value);
    let current_layer = s.handle()?;
    s.handles(2 + usize::from(since_2007))?; // TEXTSTYLE, CELTYPE, CMATERIAL
    s.handles(2)?; // DIMSTYLE, CMLSTYLE
    let (_, paper_limits) = s.space_settings(true)?;
    let (model_ucs, _) = s.space_settings(false)?;
    if r14 {
        read_r14_dim_vars(&mut s)?;
    } else {
        read_dim_vars(&mut s, since_2007, since_2010)?;
    }
    // The nine table control objects; before R2004 also VX_CONTROL.
    s.handles(9 + usize::from(!since_2004))?;
    let group_dictionary = s.handle()?;
    s.handles(1)?; // ACAD_MLINESTYLE
    let named_objects = s.handle()?;
    // R14 has no INSUNITS: its drawings are unitless.
    let insert_units = if r14 { 0 } else { read_r2000_vars(&mut s)? };
    if since_2004 {
        s.bytes(6)?; // SORTENTS .. HALOGAP
        s.shorts(2)?; // OBSCUREDCOLOR, INTERSECTIONCOLOR
        s.bytes(2)?; // OBSCUREDLTYPE, INTERSECTIONDISPLAY
        s.texts(1)?; // PROJECTNAME
    }
    let paper_space = s.handle()?;
    let model_space = s.handle()?;
    s.handles(3)?; // the BYLAYER, BYBLOCK and CONTINUOUS linetypes
    if since_2007 {
        read_r2007_tail(&mut s)?;
    } else {
        s.shorts(4)?; // four unknown shorts ("type 5/6 files")
    }
    // The data and strings must be used up exactly. The handle stream ends
    // with random fill, so what is left of it says nothing. Before R2007 the
    // one stream is padded to a byte.
    let left = s.data.remaining() + s.strings.remaining();
    if (since_2007 && left != 0) || left >= 8 {
        return Err(invalid().at(s.data.position()));
    }
    Ok(DwgHeader {
        linear_units,
        linear_precision,
        angular_units,
        angular_precision,
        angle_base,
        angles_clockwise,
        insert_units,
        linetype_scale,
        model_space_current,
        current_layer,
        model_space,
        paper_space,
        group_dictionary,
        named_objects,
        handle_seed,
        model_ucs,
        paper_limits,
    })
}

/// From TSTACKALIGN to VERSIONGUID, which R2000 added; returns `INSUNITS`.
fn read_r2000_vars(s: &mut Streams<'_, '_>) -> Result<u16, DwgError> {
    let version = s.format.version;
    let since_2004 = version >= DwgVersion::R2004;
    let since_2007 = version > DwgVersion::R2004;
    s.shorts(2)?; // TSTACKALIGN, TSTACKSIZE
    s.texts(2)?; // HYPERLINKBASE, STYLESHEET
                 // LAYOUTS, PLOTSETTINGS, PLOTSTYLES, MATERIALS, COLORS, VISUALSTYLE
    s.handles(3 + 2 * usize::from(since_2004) + usize::from(since_2007))?;
    if version >= DwgVersion::R2013 {
        s.handles(1)?;
    }
    s.data.bl()?; // CELWEIGHT, ENDCAPS, JOINSTYLE and other flags
    let insert_units = s.data.bs()?;
    if s.data.bs()? == 3 {
        s.handles(1)?; // CPSNID
    }
    // From R2007 an unlisted empty text (MENU's place), FINGERPRINTGUID, VERSIONGUID
    s.texts(usize::from(since_2007) + 2)?;
    Ok(insert_units)
}

/// The dimension variables, from DIMPOST to DIMLWE.
fn read_dim_vars(
    s: &mut Streams<'_, '_>,
    since_2007: bool,
    since_2010: bool,
) -> Result<(), DwgError> {
    s.texts(2)?; // DIMPOST, DIMAPOST
    s.bds(9)?; // DIMSCALE .. DIMTM
    if since_2007 {
        s.bds(2)?; // DIMFXL, DIMJOGANG
        s.shorts(1)?; // DIMTFILL
        s.colors(1)?; // DIMTFILLCLR
    }
    s.bools(6)?; // DIMTOL .. DIMSE2
    s.shorts(3 + usize::from(since_2007))?; // DIMTAD, DIMZIN, DIMAZIN, DIMARCSYM
    s.bds(8)?; // DIMTXT .. DIMGAP
    s.bds(1)?; // DIMALTRND
    s.bools(1)?; // DIMALT
    s.shorts(1)?; // DIMALTD
    s.bools(4)?; // DIMTOFL, DIMSAH, DIMTIX, DIMSOXD
    s.colors(3)?; // DIMCLRD, DIMCLRE, DIMCLRT
    s.shorts(11)?; // DIMADEC .. DIMJUST
    s.bools(2)?; // DIMSD1, DIMSD2
    s.shorts(4)?; // DIMTOLJ, DIMTZIN, DIMALTZ, DIMALTTZ
    s.bools(1)?; // DIMUPT
    s.shorts(1)?; // DIMATFIT
    s.bools(usize::from(since_2007) + usize::from(since_2010))?; // DIMFXLON, DIMTXTDIRECTION
    if since_2010 {
        s.bds(1)?; // DIMALTMZF
        s.texts(1)?; // DIMALTMZS
        s.bds(1)?; // DIMMZF
        s.texts(1)?; // DIMMZS
    }
    // DIMTXSTY, DIMLDRBLK, DIMBLK, DIMBLK1, DIMBLK2, then DIMLTYPE, DIMLTEX1, DIMLTEX2
    s.handles(5 + 3 * usize::from(since_2007))?;
    s.shorts(2)?; // DIMLWD, DIMLWE
    Ok(())
}

/// The variables R2007 added after the linetype handles: camera, solids,
/// lofting, geographic location and the interference and shadow settings.
fn read_r2007_tail(s: &mut Streams<'_, '_>) -> Result<(), DwgError> {
    s.bools(1)?; // CAMERADISPLAY
    s.longs(2)?;
    s.bds(1 + 5)?; // unknown, STEPSPERSEC, STEPSIZE, 3DDWFPREC, LENSLENGTH, CAMERAHEIGHT
    s.bytes(2)?; // SOLIDHIST, SHOWHIST
    s.bds(6)?; // PSOLWIDTH .. LOFTMAG2
    s.shorts(1)?; // LOFTPARAM
    s.bytes(1)?; // LOFTNORMALS
    s.bds(3)?; // LATITUDE, LONGITUDE, NORTHDIRECTION
    s.longs(1)?; // TIMEZONE
    s.bytes(4)?; // LIGHTGLYPHDISPLAY .. DGNFRAME
    s.bools(1)?;
    s.colors(1)?; // INTERFERECOLOR
    s.handles(3)?; // INTERFEREOBJVS, INTERFEREVPVS, DRAGVS
    s.bytes(1)?; // CSHADOW
    s.bds(1)?;
    if s.data.remaining() > 0 {
        // AutoCAD stops above; ACadSharp writers (Open CAD Studio) add these.
        s.shorts(4)?;
        s.longs(2)?;
        s.bools(1)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests;
