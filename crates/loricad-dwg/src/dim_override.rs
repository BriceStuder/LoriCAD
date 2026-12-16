//! The variables changed on one dimension and not in its style. AutoCAD
//! keeps them as extended data of its own application, `ACAD`: the text
//! `DSTYLE`, then between braces each variable's DXF group code and value.

use crate::common::CommonData;
use crate::dimstyle::{r14_fit, r14_unit, DimValue};
use crate::eed::EedItem;
use crate::handles::DwgHandle;
use crate::limits::DwgLimits;
use crate::object::ObjectStreams;
use crate::pass::Pass;
use crate::report::{Degradation, ImportReport};
use crate::version::DwgVersion;

/// What one dimension changes in its style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DwgDimOverrides {
    /// The variables, as in [`crate::DwgDimStyle::vars`].
    pub vars: Vec<(i32, DimValue)>,
    /// `DIMTXSTY`: the handle of a text style record.
    pub text_style: Option<DwgHandle>,
    /// `DIMBLK`, `DIMBLK1` and `DIMBLK2` by name, when changed. The name is
    /// empty for the closed filled arrowhead, which has no block.
    pub arrows: [Option<String>; 3],
}

impl DwgDimOverrides {
    pub fn is_empty(&self) -> bool {
        *self == DwgDimOverrides::default()
    }
}

/// An arrowhead before its block is named.
#[derive(Clone, Debug, PartialEq)]
enum Arrow {
    Name(String),
    Block(DwgHandle),
}

/// The overrides as stored, before handles are resolved.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct OverrideList {
    vars: Vec<(i32, DimValue)>,
    text_style: Option<DwgHandle>,
    arrows: [Option<Arrow>; 3],
}

/// One application's data on a dimension.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StoredOverrides {
    app: DwgHandle,
    /// `None` when the data did not read.
    list: Option<OverrideList>,
}

/// Reads the dimension's extended data for the second pass, which knows the
/// applications' names. A block that does not read is kept as such: it costs
/// the dimension its overrides, not its place in the drawing.
pub(crate) fn read(
    s: &ObjectStreams<'_>,
    common: &CommonData,
    limits: &DwgLimits,
) -> Vec<StoredOverrides> {
    let mut out = Vec::new();
    for block in &common.eed {
        let list = match block.items(s, limits) {
            Ok(items) => match overrides(&items, s.version()) {
                Some(list) => Some(list),
                None => continue,
            },
            Err(_) => None,
        };
        out.push(StoredOverrides {
            app: block.app,
            list,
        });
    }
    out
}

/// The pairs between the braces after `DSTYLE`, if there is such a list.
fn overrides(items: &[EedItem], version: DwgVersion) -> Option<OverrideList> {
    let start = items.windows(2).position(
        |w| matches!(w, [EedItem::Text(t), EedItem::Open] if t.eq_ignore_ascii_case("DSTYLE")),
    )?;
    let inside = items.get(start + 2..)?;
    let end = inside.iter().position(|i| *i == EedItem::Close);
    let mut rest = inside.get(..end.unwrap_or(inside.len()))?;
    let mut list = OverrideList::default();
    while let [first, after @ ..] = rest {
        rest = after;
        if let (EedItem::Int(code), [value, after @ ..]) = (first, after) {
            list.put(*code, value, version);
            rest = after;
        }
    }
    Some(list)
}

impl OverrideList {
    fn put(&mut self, code: i32, value: &EedItem, version: DwgVersion) {
        match (code, value) {
            (340, EedItem::Handle(h)) => self.text_style = Some(*h),
            (342..=344, EedItem::Handle(h)) => self.arrow(code - 342, Arrow::Block(*h)),
            // Before R2000 an arrowhead is a name.
            (5..=7, EedItem::Text(t)) => self.arrow(code - 5, Arrow::Name(t.clone())),
            (287, EedItem::Int(i)) if version < DwgVersion::R2000 => {
                self.vars.extend(r14_fit(i64::from(*i)));
            }
            (270, EedItem::Int(i)) if version < DwgVersion::R2000 => {
                self.vars.push(r14_unit(i64::from(*i)));
            }
            (_, EedItem::Int(i)) => self.vars.push((code, DimValue::Int(i64::from(*i)))),
            (_, EedItem::Real(r)) => self.vars.push((code, DimValue::Real(*r))),
            (_, EedItem::Text(t)) => self.vars.push((code, DimValue::Text(t.clone()))),
            _ => {}
        }
    }

    fn arrow(&mut self, at: i32, arrow: Arrow) {
        let slot = usize::try_from(at)
            .ok()
            .and_then(|i| self.arrows.get_mut(i));
        if let Some(slot) = slot {
            *slot = Some(arrow);
        }
    }
}

/// Keeps the name of an APPID record. Without it the application's data is
/// not AutoCAD's.
pub(crate) fn store_app(
    s: &mut ObjectStreams<'_>,
    handle: DwgHandle,
    limits: &DwgLimits,
    pass: &mut Pass,
) {
    if let Ok(name) = s.text(limits.max_string_code_units) {
        pass.apps.insert(handle, name);
    }
}

/// What AutoCAD's own data among `stored` changes. Data of another
/// application, whatever it holds, changes nothing.
pub(crate) fn resolve(
    stored: &[StoredOverrides],
    pass: &Pass,
    report: &mut ImportReport,
) -> DwgDimOverrides {
    let is_acad = |app| {
        let name = pass.apps.get(app);
        name.is_some_and(|n| n.eq_ignore_ascii_case("ACAD"))
    };
    let Some(own) = stored.iter().find(|o| is_acad(&o.app)) else {
        return DwgDimOverrides::default();
    };
    let Some(list) = &own.list else {
        report.degrade(Degradation::DimensionOverridesLost);
        return DwgDimOverrides::default();
    };
    let name = |arrow: &Arrow| match arrow {
        Arrow::Name(name) => name.clone(),
        Arrow::Block(h) => pass
            .blocks
            .get(h)
            .map(|b| b.name.clone())
            .unwrap_or_default(),
    };
    DwgDimOverrides {
        vars: list.vars.clone(),
        text_style: list.text_style,
        arrows: list.arrows.each_ref().map(|a| a.as_ref().map(name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eed::EedBlock;
    use crate::tables::BlockData;
    use crate::testkit::{BitWriter, Buffers};

    const ACAD: DwgHandle = DwgHandle(0x12);
    const OTHER: DwgHandle = DwgHandle(0x13);

    fn text(w: &mut BitWriter, version: DwgVersion, t: &str) {
        w.rc(0);
        if version.has_string_stream() {
            w.rs(t.len() as u16);
            t.encode_utf16().for_each(|u| {
                w.rs(u);
            });
        } else {
            w.rc(t.len() as u8).rc(0).rc(30);
            t.bytes().for_each(|b| {
                w.rc(b);
            });
        }
    }

    /// `body` between the braces of a `DSTYLE` list.
    fn dstyle(version: DwgVersion, body: impl FnOnce(&mut BitWriter)) -> BitWriter {
        let mut w = BitWriter::new();
        text(&mut w, version, "DSTYLE");
        w.rc(2).rc(0);
        body(&mut w);
        w.rc(2).rc(1);
        w
    }

    /// What the dimension with `data` for each application changes.
    fn changes(
        version: DwgVersion,
        data: &[(DwgHandle, BitWriter)],
    ) -> (DwgDimOverrides, ImportReport) {
        let (mut body, mut eed) = (BitWriter::new(), Vec::new());
        for (app, w) in data {
            let start = body.bit_len();
            for b in w.finish() {
                body.rc(b);
            }
            let bits = body.bit_len() - start;
            eed.push(EedBlock {
                app: *app,
                start,
                bits,
            });
        }
        let none = BitWriter::new();
        let b = Buffers::new(&body, &none, &none);
        let common = CommonData {
            handle: DwgHandle(0x90),
            eed,
            graphic_bytes: 0,
            handles_start: None,
            reactor_count: 0,
            xdictionary_missing: true,
            has_data_store: false,
            entity: None,
        };
        let stored = read(&b.streams_of(version), &common, &DwgLimits::default());
        let mut pass = Pass::default();
        pass.apps.insert(ACAD, "ACAD".into());
        pass.apps.insert(OTHER, "OTHER".into());
        let block = BlockData {
            name: "_Oblique".into(),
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
        pass.blocks.insert(DwgHandle(0x30), block);
        let mut report = ImportReport::new(version);
        (resolve(&stored, &pass, &mut report), report)
    }

    #[test]
    fn the_pairs_between_the_braces_are_the_overrides() {
        for version in [DwgVersion::R2000, DwgVersion::R2010] {
            let w = dstyle(version, |w| {
                w.rc(70).rs(140).rc(40).rd(5.0);
                w.rc(70).rs(77).rc(70).rs(0);
                w.rc(70).rs(3);
                text(w, version, "<> mm");
                w.rc(70).rs(340).rc(5).bits(0x11, 64);
                w.rc(70).rs(343).rc(5).bits(0x30, 64);
                w.rc(70).rs(344).rc(5).bits(0, 64);
            });
            let mut foreign = BitWriter::new();
            foreign.rc(70).rs(1);
            let (made, report) = changes(version, &[(OTHER, foreign), (ACAD, w)]);
            assert_eq!(
                made.vars,
                [
                    (140, DimValue::Real(5.0)),
                    (77, DimValue::Int(0)),
                    (3, DimValue::Text("<> mm".to_owned())),
                ]
            );
            assert_eq!(made.text_style, Some(DwgHandle(0x11)));
            let oblique = Some("_Oblique".to_owned());
            assert_eq!(made.arrows, [None, oblique, Some(String::new())]);
            assert!(report.degraded.is_empty());
        }
    }

    #[test]
    fn r14_overrides_have_its_old_variables() {
        let v = DwgVersion::R14;
        let body = |w: &mut BitWriter| {
            w.rc(70).rs(287).rc(70).rs(4);
            w.rc(70).rs(270).rc(70).rs(6);
            w.rc(70).rs(5);
            text(w, v, "OPEN");
        };
        let (made, _) = changes(v, &[(ACAD, dstyle(v, body))]);
        let int = |code, i| (code, DimValue::Int(i));
        assert_eq!(made.vars, [int(289, 3), int(279, 1), int(277, 4)]);
        assert_eq!(made.arrows, [Some("OPEN".to_owned()), None, None]);
    }

    #[test]
    fn another_applications_list_changes_nothing() {
        let v = DwgVersion::R2010;
        let body = |w: &mut BitWriter| {
            w.rc(70).rs(140).rc(40).rd(5.0);
        };
        let (made, report) = changes(v, &[(OTHER, dstyle(v, body))]);
        assert!(made.is_empty() && report.degraded.is_empty());
        // AutoCAD keeps other things there too.
        let mut w = BitWriter::new();
        text(&mut w, v, "MVIEW");
        w.rc(2).rc(0).rc(2).rc(1);
        assert!(changes(v, &[(ACAD, w)]).0.is_empty());
    }

    #[test]
    fn data_that_does_not_read_is_reported_when_it_is_autocads() {
        let damaged = || {
            let mut w = dstyle(DwgVersion::R2010, |_| {});
            w.rc(40).rs(0);
            w
        };
        let (made, report) = changes(DwgVersion::R2010, &[(ACAD, damaged())]);
        assert!(made.is_empty());
        let lost = Degradation::DimensionOverridesLost;
        assert_eq!(report.degraded.get(&lost), Some(&1));
        let (_, report) = changes(DwgVersion::R2010, &[(OTHER, damaged())]);
        assert!(report.degraded.is_empty());
    }
}
