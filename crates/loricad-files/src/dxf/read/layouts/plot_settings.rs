//! The `AcDbPlotSettings` part embedded in a DXF `LAYOUT` object.

use super::super::{decode, Record};
use crate::layout_import::Parsed;

pub(super) fn parse(record: &Record) -> Parsed {
    let mut parsed = Parsed::default();
    let mut subclass = "";
    for group in &record.groups {
        if group.code == 100 {
            subclass = &group.value;
            continue;
        }
        if subclass != "AcDbPlotSettings" {
            continue;
        }
        let number = || group.value.parse::<f64>().ok().filter(|v| v.is_finite());
        let integer = || group.value.parse::<i64>().ok();
        match group.code {
            2 => parsed.device = Some(decode(&group.value)),
            4 => parsed.media = Some(decode(&group.value)),
            6 => parsed.view = Some(decode(&group.value)),
            40..=43 => parsed.margins[(group.code - 40) as usize] = number(),
            46 => parsed.origin[0] = number(),
            47 => parsed.origin[1] = number(),
            48 => parsed.window[0] = number(),
            49 => parsed.window[1] = number(),
            140 => parsed.window[2] = number(),
            141 => parsed.window[3] = number(),
            142 => parsed.custom_scale[0] = number(),
            143 => parsed.custom_scale[1] = number(),
            70 => parsed.raw_flags = integer(),
            72 => parsed.units = integer(),
            73 => parsed.rotation = integer(),
            74 => parsed.area = integer(),
            7 => parsed.style_sheet = Some(decode(&group.value)),
            75 => parsed.standard_scale = integer(),
            76 => parsed.shade_mode = integer(),
            77 => parsed.shade_resolution = integer(),
            78 => parsed.shade_dpi = integer(),
            147 => parsed.standard_value = number(),
            148 => parsed.image_origin[0] = number(),
            149 => parsed.image_origin[1] = number(),
            333 => parsed.shade_handle = true,
            _ => {}
        }
    }
    parsed.window = super::plot_window::corners(parsed.window);
    parsed
}
