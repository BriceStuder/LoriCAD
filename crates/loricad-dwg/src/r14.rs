//! Entities whose fields R13 and R14 store differently from R2000 (Open
//! Design Specification §20.4, "R13-R14 Only"), where the difference is a
//! whole layout rather than a field or two.

use crate::entities::LineData;
use crate::error::DwgError;
use crate::handles::DwgHandle;
use crate::limits::DwgLimits;
use crate::object::ObjectStreams;
use crate::text::{style_handle, TextData};

/// TEXT (§20.4.3) before R2000: every value is stored, with no flag byte to
/// leave out the defaults. The alignment point is stored even for text on
/// the left of the baseline, where it means nothing; it is kept only when
/// the alignment uses it, as R2000 does.
pub(crate) fn read_text(
    s: &mut ObjectStreams<'_>,
    base: DwgHandle,
    limits: &DwgLimits,
) -> Result<TextData, DwgError> {
    let d = &mut s.data;
    let elevation = d.bd()?;
    let insertion = d.rd2()?;
    let alignment = d.rd2()?;
    let extrusion = d.bd3()?;
    d.bd()?; // thickness
    let oblique = d.bd()?;
    let rotation = d.bd()?;
    let height = d.bd()?;
    let width_factor = d.bd()?;
    let value = s.text(limits.max_string_code_units)?;
    let d = &mut s.data;
    let generation = d.bs()?;
    let horizontal = d.bs()?;
    let vertical = d.bs()?;
    let style = style_handle(s, base, limits)?;
    Ok(TextData {
        elevation,
        insertion,
        alignment: (horizontal != 0 || vertical != 0).then_some(alignment),
        extrusion,
        oblique,
        rotation,
        height,
        width_factor,
        value,
        generation,
        horizontal,
        vertical,
        style,
    })
}

/// LINE (§20.4.21) before R2000: both points whole, and the thickness and
/// extrusion without their bit forms.
pub(crate) fn read_line(s: &mut ObjectStreams<'_>) -> Result<LineData, DwgError> {
    let d = &mut s.data;
    let (start, end) = (d.bd3()?, d.bd3()?);
    d.bd()?; // thickness
    let extrusion = d.bd3()?;
    Ok(LineData {
        start,
        end,
        extrusion,
    })
}
