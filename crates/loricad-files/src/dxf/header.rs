//! What a DXF header sets on the drawing when it is read, and the variables
//! both writers put in it.

use loricad_core::Document;

use super::write::Out;

/// What reading a header found that the user should be told.
pub(super) struct Applied {
    /// The Model tab's coordinate system was 3D or mirrored and so left as
    /// World.
    pub tilted: bool,
    /// `$MEASUREMENT` disagreed with the drawing's unit and was replaced.
    pub measurement_corrected: bool,
}

/// Apply the header's groups (code, value) to `document`: its units, linetype
/// scale, point style and the Model tab's coordinate system.
pub(super) fn apply<'a>(
    groups: impl Iterator<Item = (i32, &'a str)> + Clone,
    document: &mut Document,
) -> Applied {
    let (units, measurement_corrected) = super::units::read_header(groups.clone());
    document.set_units(units);
    super::linetypes::apply_header(groups.clone(), document);
    super::point_style::apply_header(groups.clone(), document);
    super::modify_settings::apply_header(groups.clone(), document);
    let for_xrefs = groups.clone();
    let tilted = super::ccs::apply_header(groups, document);
    apply_xrefs(for_xrefs, document);
    Applied {
        tilted,
        measurement_corrected,
    }
}

/// Write the variables that R12 and R2000 share: the point style, what FILLET
/// and CHAMFER remember, the current layer and the Model tab's coordinate
/// system.
pub(super) fn write(out: &mut Out, document: &Document) {
    super::point_style::write_header(out, document);
    super::modify_settings::write_header(out, document);
    super::current_layer::write_header(out, document);
    super::ccs::write_header(out, document);
}

/// `$INSBASE`, `$VISRETAIN` and `$XCLIPFRAME`, which an external-reference
/// snapshot needs.
fn apply_xrefs<'a>(groups: impl Iterator<Item = (i32, &'a str)>, document: &mut Document) {
    let mut name = "";
    let mut base = loricad_core::Point::default();
    let mut visretain = None;
    let mut clip_frame = None;
    for (code, value) in groups {
        if code == 9 {
            name = value;
            continue;
        }
        match (name, code) {
            ("$INSBASE", 10) => base.x = value.trim().parse().unwrap_or(0.0),
            ("$INSBASE", 20) => base.y = value.trim().parse().unwrap_or(0.0),
            ("$VISRETAIN", 70) => visretain = value.trim().parse::<i32>().ok(),
            ("$XCLIPFRAME", 70 | 280) => clip_frame = value.trim().parse::<u8>().ok(),
            _ => {}
        }
    }
    if base.x.is_finite() && base.y.is_finite() {
        document.set_insert_base(base);
    }
    if let Some(keep) = visretain {
        document.set_visretain(keep != 0);
    }
    if let Some(frame) = clip_frame {
        document.set_xclip_frame(frame);
    }
}
