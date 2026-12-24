//! LoriCAD's own data on scale zones (see `dxf::zone_scale`).

use super::{Importer, Record};
use crate::dxf::zone_scale;

fn pairs(record: &Record) -> impl Iterator<Item = (i32, &str)> {
    record.groups.iter().map(|g| (g.code, g.value.as_str()))
}

/// The scale the annotation `record` was sized for.
pub(super) fn annotation_scale(record: &Record) -> Option<f64> {
    zone_scale::read(pairs(record), zone_scale::ZONE_SCALE)
}

/// The scale the viewport `record` was given before it was zoomed.
pub(super) fn given_scale(record: &Record) -> Option<f64> {
    zone_scale::read(pairs(record), zone_scale::GIVEN_SCALE)
}

impl Importer {
    /// An XRECORD: whether the drawing sizes annotations by zone, if it is
    /// the one that says so.
    pub(super) fn zone_sizing(&mut self, record: &Record) {
        if let Some(on) = zone_scale::read_sizing(pairs(record)) {
            self.document.set_zone_sizing(Some(on));
        }
    }
}
