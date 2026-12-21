//! ATTRIB and ATTDEF (sections 20.4.4 and 20.4.5): text with a tag and
//! modes. An ATTRIB is read for the reference that owns it, and an ATTDEF is
//! a template shape. The multiline kind (2018) embeds a multiline text that
//! holds its value and box (see `attrib_lines`).

use crate::attrib_lines::{read_embedded, EmbeddedLines};
use crate::error::DwgError;
use crate::handles::DwgHandle;
use crate::limits::DwgLimits;
use crate::object::ObjectStreams;
use crate::report::{ImportReport, Skipped};
use crate::shapes::{DwgAttribute, DwgAttributeLines, Shape};
use crate::text::{line, read_text, TextData};
use crate::version::DwgVersion;

/// An ATTRIB or ATTDEF: a text with a tag and flags, and for the multiline
/// kind the text it embeds.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AttribData {
    pub text: TextData,
    pub lines: Option<EmbeddedLines>,
    pub invisible: bool,
    pub constant: bool,
    /// The mode bits as stored: invisible 1, constant 2, verify 4, preset 8.
    pub flags: u8,
    pub tag: String,
    /// An ATTDEF's prompt (empty for an ATTRIB).
    pub prompt: String,
    pub field_length: u16,
    pub lock_position: bool,
}

/// ATTRIB and ATTDEF (§20.4.4 and §20.4.5): the TEXT fields, a version byte,
/// from 2018 the kind and, multiline, the embedded text, then the tag, field
/// length, flags and the position lock. An ATTDEF's prompt follows.
pub(crate) fn read_attrib(
    s: &mut ObjectStreams<'_>,
    base: DwgHandle,
    version: DwgVersion,
    limits: &DwgLimits,
    definition: bool,
) -> Result<AttribData, DwgError> {
    let text = read_text(s, base, limits)?;
    if version >= DwgVersion::R2010 {
        s.data.rc()?; // version
    }
    // 1 single line, 2 multiline ATTRIB, 4 multiline ATTDEF.
    let multiline = version >= DwgVersion::R2018 && s.data.rc()? != 1;
    let lines = if multiline {
        Some(read_embedded(s, limits)?)
    } else {
        None
    };
    let tag = s.text(limits.max_string_code_units)?;
    let field_length = s.data.bs()?;
    let flags = s.data.rc()?;
    let lock_position = version > DwgVersion::R2004 && s.data.bit()?;
    let prompt = if definition {
        s.text(limits.max_string_code_units)?
    } else {
        String::new()
    };
    Ok(AttribData {
        text,
        lines,
        invisible: flags & 1 != 0,
        constant: flags & 2 != 0,
        flags,
        tag,
        prompt,
        field_length,
        lock_position,
    })
}

/// The text of an attribute. A multiline one hangs from its alignment point
/// whatever its justification, as AutoCAD places it (its insertion point
/// stands in when the alignment point is not stored).
fn text_of(d: &AttribData, report: &mut ImportReport) -> Result<Shape, Skipped> {
    let Some(lines) = &d.lines else {
        return line(&d.text, report, true);
    };
    let anchor = d
        .text
        .alignment
        .unwrap_or([lines.insertion[0], lines.insertion[1]]);
    let text = TextData {
        insertion: anchor,
        alignment: Some(anchor),
        ..d.text.clone()
    };
    line(&text, report, true)
}

/// The box and value of a multiline attribute.
fn lines_of(d: &AttribData) -> Result<Option<DwgAttributeLines>, Skipped> {
    let Some(lines) = &d.lines else {
        return Ok(None);
    };
    if !lines.width.is_finite() || lines.width < 0.0 {
        return Err(Skipped::InvalidGeometry);
    }
    Ok(Some(DwgAttributeLines {
        width: lines.width,
        contents: lines.contents.clone(),
    }))
}

/// An ATTRIB: the value it holds and how it is set, for the reference that
/// owns it. `hidden` is the entity itself being switched off.
pub(crate) fn attribute(
    d: &AttribData,
    hidden: bool,
    report: &mut ImportReport,
) -> Result<DwgAttribute, Skipped> {
    Ok(DwgAttribute {
        tag: d.tag.clone(),
        flags: d.flags | u8::from(hidden),
        lock_position: d.lock_position,
        field_length: d.field_length,
        text: text_of(d, report)?,
        lines: lines_of(d)?,
    })
}

/// An ATTDEF: the template, with its default value as its text.
pub(crate) fn definition(d: &AttribData, report: &mut ImportReport) -> Result<Shape, Skipped> {
    Ok(Shape::AttributeDefinition {
        tag: d.tag.clone(),
        prompt: d.prompt.clone(),
        flags: d.flags,
        lock_position: d.lock_position,
        field_length: d.field_length,
        text: Box::new(text_of(d, report)?),
        lines: lines_of(d)?,
    })
}
