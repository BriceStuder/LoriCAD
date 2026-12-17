//! The fields every object and entity starts with (Open Design Specification
//! §20.1, §20.2, §20.4.1 and §20.4.2). The "no links" bit comes before the
//! colour only up to R2000; R2004 dropped it with the links it announces,
//! and the supplied drawings of R2010 and later have no room for it. Before
//! R2000 the count of bits before the handle stream sits among these fields,
//! a bit says whether the linetype is ByLayer, there is no plot style or
//! lineweight, and the layer and linetype handles come before the links.
//! Reading them is a check as well as a step: an object's own handle must
//! match the one the object map gave it.

use crate::bit::BitReader;
use crate::eed::EedBlock;
use crate::error::{DwgError, DwgErrorKind};
use crate::handles::DwgHandle;
use crate::limits::DwgLimits;
use crate::lineweight::BY_LAYER;
use crate::object::ObjectStreams;
use crate::version::DwgVersion;

/// An entity's colour as stored (ENC, §2.11).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EntityColor {
    /// The colour index: 0 ByBlock, 1 to 255, 256 ByLayer, 257 ByBlock.
    pub index: u16,
    /// A true colour, as 0x00RRGGBB.
    pub rgb: Option<u32>,
    /// An `AcDbColor` (colour book) handle follows in the handle stream.
    pub has_book_handle: bool,
    pub transparency: Option<u32>,
}

/// What only entities carry, between the data and the entity's own fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EntityData {
    /// 0: the owner handle is stored; 1: paper space; 2: model space.
    pub entity_mode: u8,
    /// The previous and next entity handles follow in the handle stream
    /// (before R2004, when the "no links" bit is clear).
    pub links: bool,
    /// Before R2004, the "no links" bit is set: the neighbours are the
    /// handles one below and one above.
    pub assumed_links: bool,
    pub color: EntityColor,
    pub linetype_scale: f64,
    /// 0 ByLayer, 1 ByBlock, 2 Continuous, 3 a handle follows.
    pub linetype_flags: u8,
    pub plotstyle_flags: u8,
    pub material_flags: u8,
    pub shadow_flags: u8,
    /// Full, face and edge visual style handles follow.
    pub visual_styles: [bool; 3],
    /// Bit 0 set: the entity is invisible.
    pub invisible: u16,
    /// A lineweight code: 0 to 23 select standard values, 29 ByBlock, 30 ByLayer.
    pub lineweight: u8,
}

/// The common fields read from the data stream.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CommonData {
    pub handle: DwgHandle,
    /// Where each application's extended entity data is.
    pub eed: Vec<EedBlock>,
    pub graphic_bytes: u64,
    /// Before R2000, where the handle stream begins, in bits from the start
    /// of the body; it is stored among these fields.
    pub handles_start: Option<u64>,
    pub reactor_count: u32,
    pub xdictionary_missing: bool,
    pub has_data_store: bool,
    pub entity: Option<EntityData>,
}

/// The common handles read from the handle stream.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CommonHandles {
    pub owner: Option<DwgHandle>,
    pub reactors: Vec<DwgHandle>,
    pub xdictionary: Option<DwgHandle>,
    pub layer: Option<DwgHandle>,
    pub linetype: Option<DwgHandle>,
    /// Before R2004, the entity after this one among its owner's: stored, or
    /// when the "no links" bit is set the next handle (§20.4.1, "links are
    /// assumed +1, -1"). `None` for the last, and from R2004.
    pub next: Option<DwgHandle>,
}

/// A colour as the tables store it (CMC, §2.11): an index (zero in the
/// supplied drawings), a packed value whose top byte says what it is (0xC2
/// true colour, 0xC3 an index in the low byte, 0xC0 ByLayer, 0xC1 ByBlock),
/// and optional names. Before R2004 there is only the index.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TableColor {
    pub index: u16,
    pub packed: u32,
    pub name: Option<String>,
    pub book_name: Option<String>,
}

impl TableColor {
    /// The AutoCAD colour index, wherever this colour keeps it.
    pub fn aci(&self) -> Option<u8> {
        if self.packed >> 24 == 0xC3 {
            Some(self.packed as u8)
        } else {
            u8::try_from((self.index as i16).unsigned_abs())
                .ok()
                .filter(|&i| i != 0)
        }
    }

    /// The true colour as 0x00RRGGBB, when the colour is one.
    pub fn true_color(&self) -> Option<u32> {
        (self.packed >> 24 == 0xC2).then_some(self.packed & 0x00FF_FFFF)
    }
}

pub(crate) fn read_table_color(
    s: &mut ObjectStreams<'_>,
    limits: &DwgLimits,
) -> Result<TableColor, DwgError> {
    let index = s.data.bs()?;
    if s.version() < DwgVersion::R2004 {
        return Ok(TableColor {
            index,
            packed: 0,
            name: None,
            book_name: None,
        });
    }
    let packed = s.data.bl()?;
    let flags = s.data.rc()?;
    let max = limits.max_string_code_units;
    let name = if flags & 1 != 0 {
        Some(s.text(max)?)
    } else {
        None
    };
    let book_name = if flags & 2 != 0 {
        Some(s.text(max)?)
    } else {
        None
    };
    Ok(TableColor {
        index,
        packed,
        name,
        book_name,
    })
}

/// An entity's colour: from R2004 an ENC, before only the index (a CMC).
fn read_color(data: &mut BitReader<'_>, version: DwgVersion) -> Result<EntityColor, DwgError> {
    let value = data.bs()?;
    if version < DwgVersion::R2004 {
        return Ok(EntityColor {
            index: value,
            rgb: None,
            has_book_handle: false,
            transparency: None,
        });
    }
    let rgb = if value & 0x8000 != 0 {
        Some(data.bl()? & 0x00FF_FFFF)
    } else {
        None
    };
    let transparency = if value & 0x2000 != 0 {
        Some(data.bl()?)
    } else {
        None
    };
    Ok(EntityColor {
        index: value & 0x1FFF,
        rgb,
        has_book_handle: value & 0x4000 != 0,
        transparency,
    })
}

fn read_entity_data(
    data: &mut BitReader<'_>,
    version: DwgVersion,
    entity_mode: u8,
) -> Result<EntityData, DwgError> {
    let old = version < DwgVersion::R2004;
    // Before R2000 one bit says whether the linetype is ByLayer; otherwise
    // its handle follows. There is no plot style and no lineweight.
    let by_layer_linetype = version < DwgVersion::R2000 && data.bit()?;
    let no_links = old && data.bit()?;
    let (links, assumed_links) = (old && !no_links, no_links);
    let color = read_color(data, version)?;
    let linetype_scale = data.bd()?;
    if version < DwgVersion::R2000 {
        return Ok(EntityData {
            entity_mode,
            links,
            assumed_links,
            color,
            linetype_scale,
            linetype_flags: if by_layer_linetype { 0 } else { 3 },
            plotstyle_flags: 0,
            material_flags: 0,
            shadow_flags: 0,
            visual_styles: [false; 3],
            invisible: data.bs()?,
            lineweight: BY_LAYER,
        });
    }
    let linetype_flags = data.bb()?;
    // Materials and shadows came with R2007, and in the files they come
    // before the plot style flags, not after them as the specification lists
    // them: the same drawing saved in 2004 and 2010 format keeps its values
    // only when read this way, and then a material flag of 3 is followed by
    // a MATERIAL handle and a plot style flag of 3 by the named plot style's.
    let (material_flags, shadow_flags, plotstyle_flags) = if version > DwgVersion::R2004 {
        (data.bb()?, data.rc()?, data.bb()?)
    } else {
        (0, 0, data.bb()?)
    };
    let visual_styles = if version >= DwgVersion::R2010 {
        [data.bit()?, data.bit()?, data.bit()?]
    } else {
        [false; 3]
    };
    let invisible = data.bs()?;
    let lineweight = data.rc()?;
    Ok(EntityData {
        entity_mode,
        links,
        assumed_links,
        color,
        linetype_scale,
        linetype_flags,
        plotstyle_flags,
        material_flags,
        shadow_flags,
        visual_styles,
        invisible,
        lineweight,
    })
}

/// Reads the common fields at the start of an object's data stream, after its
/// type. `is_entity` selects the extra entity fields.
pub(crate) fn read_common_data(
    data: &mut BitReader<'_>,
    is_entity: bool,
    version: DwgVersion,
    limits: &DwgLimits,
) -> Result<CommonData, DwgError> {
    let handle = DwgHandle(data.handle(limits.max_handle_bytes)?.value);
    let mut eed = Vec::new();
    loop {
        let size = u64::from(data.bs()?);
        if size == 0 {
            break;
        }
        let app = DwgHandle(data.handle(limits.max_handle_bytes)?.value);
        let (start, bits) = (data.position(), size * 8);
        data.skip(bits)?;
        eed.push(EedBlock { app, start, bits });
    }
    let mut graphic_bytes = 0;
    if is_entity && data.bit()? {
        // A 64-bit size from R2010, 32-bit before.
        graphic_bytes = if version >= DwgVersion::R2010 {
            data.bll()?
        } else {
            u64::from(data.rl()?)
        };
        let bits = graphic_bytes.checked_mul(8);
        data.skip(bits.ok_or_else(|| data.error(DwgErrorKind::InvalidObject))?)?;
    }
    let handles_start = if version < DwgVersion::R2000 {
        Some(u64::from(data.rl()?))
    } else {
        None
    };
    let entity_mode = if is_entity { data.bb()? } else { 0 };
    let reactor_count = data.bl()?;
    // From R2004 an object may have no extension dictionary handle.
    let xdictionary_missing = version >= DwgVersion::R2004 && data.bit()?;
    let has_data_store = version.has_r2013_object_binary_flag() && data.bit()?;
    let entity = if is_entity {
        Some(read_entity_data(data, version, entity_mode)?)
    } else {
        None
    };
    Ok(CommonData {
        handle,
        eed,
        graphic_bytes,
        handles_start,
        reactor_count,
        xdictionary_missing,
        has_data_store,
        entity,
    })
}

/// Whether the links of an entity that stores none are its neighbouring
/// handles: before R2004, when its "no links" bit is set.
fn common_links_assumed(common: &CommonData) -> bool {
    common.entity.is_some_and(|e| e.assumed_links)
}

/// Reads the common handles at the start of an object's handle stream.
pub(crate) fn read_common_handles(
    handles: &mut BitReader<'_>,
    common: &CommonData,
    limits: &DwgLimits,
) -> Result<CommonHandles, DwgError> {
    let base = common.handle;
    let next = |handles: &mut BitReader<'_>| -> Result<Option<DwgHandle>, DwgError> {
        let reference = handles.handle(limits.max_handle_bytes)?;
        reference
            .resolve(base)
            .map_err(|e| e.at(handles.position()))
    };
    let mut out = CommonHandles::default();
    if common.entity.is_none_or(|e| e.entity_mode == 0) {
        out.owner = next(handles)?;
    }
    for _ in 0..common.reactor_count {
        if let Some(reactor) = next(handles)? {
            out.reactors.push(reactor);
        }
    }
    if !common.xdictionary_missing {
        out.xdictionary = next(handles)?;
    }
    let Some(entity) = common.entity else {
        return Ok(out);
    };
    // Before R2000 the layer and the linetype come before the links.
    let early = common.handles_start.is_some();
    if early {
        out.layer = next(handles)?;
        if entity.linetype_flags == 3 {
            out.linetype = next(handles)?;
        }
    }
    if entity.links {
        next(handles)?; // the previous entity
        out.next = next(handles)?;
    } else if common_links_assumed(common) {
        out.next = base.0.checked_add(1).map(DwgHandle);
    }
    if entity.color.has_book_handle {
        next(handles)?;
    }
    if !early {
        out.layer = next(handles)?;
        if entity.linetype_flags == 3 {
            out.linetype = next(handles)?;
        }
    }
    if entity.material_flags == 3 {
        next(handles)?;
    }
    if entity.plotstyle_flags == 3 {
        next(handles)?;
    }
    for present in entity.visual_styles {
        if present {
            next(handles)?;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::DwgStage;
    use crate::testkit::BitWriter;

    /// An entity's common data after its mode, with the given flags written
    /// in the R2010 order: linetype, material, shadow, plot style.
    fn entity_2010(material: u8, shadow: u8, plotstyle: u8) -> EntityData {
        let mut w = BitWriter::new();
        w.bs(256).bd(1.0).bits(0, 2);
        w.bits(u64::from(material), 2)
            .rc(shadow)
            .bits(u64::from(plotstyle), 2);
        w.bit(false).bit(false).bit(false).bs(0).rc(29);
        let bytes = w.finish();
        let mut r = BitReader::new(&bytes, DwgStage::Object);
        read_entity_data(&mut r, DwgVersion::R2010, 2).unwrap()
    }

    #[test]
    fn from_r2007_the_plot_style_flags_follow_the_material_and_shadow_ones() {
        let e = entity_2010(0, 0, 3);
        assert_eq!(
            (e.material_flags, e.shadow_flags, e.plotstyle_flags),
            (0, 0, 3)
        );
        let e = entity_2010(3, 1, 2);
        assert_eq!(
            (e.material_flags, e.shadow_flags, e.plotstyle_flags),
            (3, 1, 2)
        );
        assert_eq!(e.lineweight, 29, "the fields after the flags stay in step");
    }

    #[test]
    fn a_named_plot_style_handle_comes_before_the_objects_own() {
        let common = CommonData {
            handle: DwgHandle(0x40),
            eed: Vec::new(),
            graphic_bytes: 0,
            handles_start: None,
            reactor_count: 0,
            xdictionary_missing: true,
            has_data_store: false,
            entity: Some(entity_2010(0, 0, 3)),
        };
        let mut w = BitWriter::new();
        w.handle(5, 0x10).handle(5, 0x2708).handle(5, 0x2739);
        let bytes = w.finish();
        let mut r = BitReader::new(&bytes, DwgStage::Object);
        let limits = DwgLimits::default();
        let refs = read_common_handles(&mut r, &common, &limits).unwrap();
        assert_eq!(refs.layer, Some(DwgHandle(0x10)));
        let own = r.handle(limits.max_handle_bytes).unwrap().value;
        assert_eq!(own, 0x2739, "an insert's block, not the plot style");
    }
}
