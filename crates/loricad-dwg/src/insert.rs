//! INSERT, a block reference (Open Design Specification §20.4.9).

use crate::bit::BitReader;
use crate::entities::Point3;
use crate::error::{DwgError, DwgErrorKind};
use crate::handles::DwgHandle;
use crate::limits::{check, DwgLimits};
use crate::object::ObjectStreams;
use crate::version::DwgVersion;

/// A block reference. Its insertion point and rotation are in the system
/// its extrusion gives, as for a circle.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct InsertData {
    pub insertion: Point3,
    pub scale: Point3,
    /// Counter-clockwise radians.
    pub rotation: f64,
    pub extrusion: Point3,
    /// The block record it places.
    pub block: Option<DwgHandle>,
    /// How many attributes (ATTRIB) it owns.
    pub attributes: u32,
    /// The handles of those attributes, in order.
    pub attribute_handles: Vec<DwgHandle>,
}

/// INSERT (§20.4.9). After the common handles come the block record, then each owned ATTRIB and their SEQEND.
/// Before R2004 there is no count of attributes, and the handles give the
/// first and the last, for [`crate::chain::resolve`].
pub(crate) fn read_insert(
    s: &mut ObjectStreams<'_>,
    base: DwgHandle,
    limits: &DwgLimits,
) -> Result<InsertData, DwgError> {
    let old = s.version() < DwgVersion::R2000;
    let d = &mut s.data;
    let insertion = d.bd3()?;
    // Before R2000 the three scales are plain BDs (§20.4.9, "R13-R14 Only").
    let scale = if old { d.bd3()? } else { read_scale(d)? };
    let rotation = d.bd()?;
    let extrusion = d.bd3()?;
    let has_attributes = d.bit()?;
    let lists = s.version().lists_owned();
    let d = &mut s.data;
    let attributes = if has_attributes && lists { d.bl()? } else { 0 };
    check(
        d.stage(),
        "block attributes",
        u64::from(attributes),
        limits.max_collection_items,
    )?;
    let h = &mut s.handles;
    let block = h
        .handle(limits.max_handle_bytes)?
        .resolve(base)
        .map_err(|e| e.at(h.position()))?;
    if u64::from(attributes) * 8 > h.remaining() {
        return Err(h.error(DwgErrorKind::Truncated));
    }
    let mut attribute_handles = Vec::with_capacity(attributes as usize);
    if has_attributes && !lists {
        attribute_handles = crate::chain::read_ends(h, base, limits)?;
    }
    for _ in 0..attributes {
        let reference = h.handle(limits.max_handle_bytes)?;
        let handle = reference.resolve(base).map_err(|e| e.at(h.position()))?;
        attribute_handles.extend(handle);
    }
    Ok(InsertData {
        insertion,
        scale,
        rotation,
        extrusion,
        block,
        attributes,
        attribute_handles,
    })
}

/// The scale from R2000, stored by a two-bit form: 3 is (1, 1, 1); 2 one
/// value for all three; 1 an X of 1 with Y and Z defaulting to it; 0 X then
/// Y and Z defaulting to X.
fn read_scale(d: &mut BitReader<'_>) -> Result<Point3, DwgError> {
    Ok(match d.bb()? {
        3 => [1.0; 3],
        2 => {
            let x = d.rd()?;
            [x; 3]
        }
        1 => [1.0, d.dd(1.0)?, d.dd(1.0)?],
        _ => {
            let x = d.rd()?;
            [x, d.dd(x)?, d.dd(x)?]
        }
    })
}
