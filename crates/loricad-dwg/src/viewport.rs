//! VIEWPORT (Open Design Specification §20.4.33): a window on a sheet that
//! shows the model. Before R2000 the entity holds its place alone, and its
//! view and frozen layers are extended data of the application `ACAD` (the
//! text `MVIEW`, as in DXF). Before R2004 a VP_ENT_HDR record (§20.4.71)
//! says whether it is on.

use crate::common::{CommonData, CommonHandles};
use crate::eed::EedItem;
use crate::entities::Point3;
use crate::error::{DwgError, DwgErrorKind};
use crate::handles::DwgHandle;
use crate::limits::{check, DwgLimits};
use crate::object::ObjectStreams;
use crate::pass::{Pass, Record, Stored};
use crate::report::Skipped;
use crate::shapes::{all_sane, Shape};
use crate::tables::{next_handle, skip_record_flags};
use crate::types::FixedType;
use crate::version::DwgVersion;

/// The flags (DXF group 90) read here.
const PERSPECTIVE: u32 = 1;
const LOCKED: u32 = 0x4000;
const CLIPPED: u32 = 0x1_0000;
const OFF: u32 = 0x2_0000;

/// A viewport, with the view as the file gives it: it may look at the model
/// from any side.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DwgViewport {
    /// Its middle and its size on the sheet.
    pub center: [f64; 2],
    pub width: f64,
    pub height: f64,
    /// The point looked at, and the direction from it to the eye.
    pub target: Point3,
    pub direction: Point3,
    pub perspective: bool,
    /// The middle of the view, from the target and along the view's own axes.
    pub view_center: [f64; 2],
    /// How much of the model the height shows.
    pub view_height: f64,
    /// How far the view turns the model, in radians counter-clockwise.
    pub twist: f64,
    pub locked: bool,
    pub on: bool,
    /// The layers hidden in this viewport alone.
    pub frozen: Vec<DwgHandle>,
    /// The object whose outline it takes, when it is not rectangular.
    pub outline: Option<DwgHandle>,
    /// The origin and the X and Y directions of its own coordinate system.
    pub ucs: Option<[Point3; 3]>,
}

impl DwgViewport {
    /// Whether it shows the sheet as it is, at 1:1: the one AutoCAD keeps
    /// for the sheet itself does.
    pub(crate) fn shows_the_sheet(&self) -> bool {
        let same = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(1.0);
        same(self.center[0], self.view_center[0])
            && same(self.center[1], self.view_center[1])
            && same(self.height, self.view_height)
    }
}

/// A viewport as stored.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ViewportData {
    pub viewport: DwgViewport,
    /// Before R2004, the record that says whether it is on.
    pub state: Option<DwgHandle>,
}

pub(crate) fn read(
    s: &mut ObjectStreams<'_>,
    common: &CommonData,
    limits: &DwgLimits,
) -> Result<ViewportData, DwgError> {
    let center = s.data.bd3()?;
    let mut viewport = DwgViewport {
        center: [center[0], center[1]],
        width: s.data.bd()?,
        height: s.data.bd()?,
        on: true,
        ..DwgViewport::default()
    };
    let state = if s.version() < DwgVersion::R2000 {
        read_mview(s, common, limits, &mut viewport)?;
        next_handle(s, common.handle, limits)?
    } else {
        read_view(s, common.handle, limits, &mut viewport)?
    };
    Ok(ViewportData { viewport, state })
}

/// The fields from R2000, up to the coordinate system; what follows it
/// (elevation, shading, lights) is not used. Returns the state record.
fn read_view(
    s: &mut ObjectStreams<'_>,
    base: DwgHandle,
    limits: &DwgLimits,
    v: &mut DwgViewport,
) -> Result<Option<DwgHandle>, DwgError> {
    let d = &mut s.data;
    v.target = d.bd3()?;
    v.direction = d.bd3()?;
    v.twist = d.bd()?;
    v.view_height = d.bd()?;
    for _ in 0..4 {
        d.bd()?; // lens length, front and back clipping, snap angle
    }
    v.view_center = d.rd2()?;
    for _ in 0..3 {
        d.rd2()?; // snap base, snap and grid spacing
    }
    d.bs()?; // circle zoom
    if s.version() >= DwgVersion::R2007 {
        s.data.bs()?; // major grid lines
    }
    let frozen = u64::from(s.data.bl()?);
    let stage = s.data.stage();
    check(stage, "frozen layers", frozen, limits.max_collection_items)?;
    let flags = s.data.bl()?;
    v.perspective = flags & PERSPECTIVE != 0;
    v.locked = flags & LOCKED != 0;
    v.on = flags & OFF == 0;
    s.text(limits.max_string_code_units)?; // plot style sheet
    let d = &mut s.data;
    d.rc()?; // render mode
    d.bit()?; // the system's icon is at its origin
    d.bit()?; // the system stays with the viewport
    v.ucs = Some([d.bd3()?, d.bd3()?, d.bd3()?]);

    if frozen * 8 > s.handles.remaining() {
        return Err(s.handles.error(DwgErrorKind::Truncated));
    }
    for _ in 0..frozen {
        v.frozen.extend(next_handle(s, base, limits)?);
    }
    let outline = next_handle(s, base, limits)?;
    v.outline = outline.filter(|_| flags & CLIPPED != 0);
    if s.version() < DwgVersion::R2004 {
        next_handle(s, base, limits)
    } else {
        Ok(None)
    }
}

/// The view in the extended data, in the order the DXF reference gives:
/// `MVIEW`, then between braces the version, the target, the direction, the
/// twist, the height and the centre of the view, the lens length, the two
/// clipping planes, the view mode and the display settings; then, between
/// braces of their own, the frozen layers.
fn read_mview(
    s: &ObjectStreams<'_>,
    common: &CommonData,
    limits: &DwgLimits,
    v: &mut DwgViewport,
) -> Result<(), DwgError> {
    for block in &common.eed {
        let Ok(items) = block.items(s, limits) else {
            continue;
        };
        let start = items.windows(2).position(
            |w| matches!(w, [EedItem::Text(t), EedItem::Open] if t.eq_ignore_ascii_case("MVIEW")),
        );
        let Some(inside) = start.and_then(|at| items.get(at + 2..)) else {
            continue;
        };
        use EedItem::{Int, Point, Real};
        if let [Int(_), Point(target), Point(direction), Real(twist), Real(height), Real(x), Real(y), Real(_), Real(_), Real(_), Int(mode), rest @ ..] =
            inside
        {
            v.target = *target;
            v.direction = *direction;
            v.twist = *twist;
            v.view_height = *height;
            v.view_center = [*x, *y];
            v.perspective = *mode as u32 & PERSPECTIVE != 0;
            v.frozen = rest
                .iter()
                .filter_map(|item| match item {
                    EedItem::Layer(layer) => Some(*layer),
                    _ => None,
                })
                .collect();
            return Ok(());
        }
    }
    Err(s.data.error(DwgErrorKind::InvalidObject))
}

/// Keeps a viewport, or whether the one a VP_ENT_HDR record goes with is on;
/// false for any other object. A viewport that does not read is left out and
/// counted, and a record that does not leaves its viewport on.
pub(crate) fn store(
    s: &mut ObjectStreams<'_>,
    kind: FixedType,
    (common, refs): (&CommonData, &CommonHandles),
    limits: &DwgLimits,
    pass: &mut Pass,
) -> bool {
    match kind {
        FixedType::Viewport => match read(s, common, limits) {
            Ok(data) => {
                let record = Record {
                    look: crate::mesh::look_of(common, refs),
                    stored: Stored::Viewport(Box::new(data)),
                };
                pass.records.insert(common.handle, record);
            }
            Err(_) => {
                let why = "VIEWPORT (unreadable)".to_owned();
                pass.others.insert(common.handle, why);
            }
        },
        FixedType::VpEntHdr => {
            if let Ok(on) = read_state(s, limits) {
                pass.viewports_on.insert(common.handle, on);
            }
        }
        _ => return false,
    }
    true
}

fn read_state(s: &mut ObjectStreams<'_>, limits: &DwgLimits) -> Result<bool, DwgError> {
    s.text(limits.max_string_code_units)?; // always empty
    skip_record_flags(s)?;
    s.data.bit()
}

pub(crate) fn viewport(d: &ViewportData, pass: &Pass) -> Result<Shape, Skipped> {
    let mut v = d.viewport.clone();
    let sizes = [v.width, v.height, v.view_height];
    let sane = all_sane(&v.center)
        && all_sane(&v.target)
        && all_sane(&v.view_center)
        && all_sane(&sizes)
        && sizes.iter().all(|s| *s > 0.0)
        && v.direction.iter().all(|c| c.is_finite())
        && v.twist.is_finite();
    if !sane {
        return Err(Skipped::InvalidGeometry);
    }
    if let Some(on) = d.state.and_then(|h| pass.viewports_on.get(&h)) {
        v.on = *on;
    }
    Ok(Shape::Viewport(Box::new(v)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eed::EedBlock;
    use crate::testkit::{BitWriter, Buffers};

    const LAYER: u64 = 0x31;
    const OUTLINE: u64 = 0x50;
    const STATE: u64 = 0x60;

    fn common(eed: Vec<EedBlock>) -> CommonData {
        CommonData {
            handle: DwgHandle(0x40),
            eed,
            graphic_bytes: 0,
            handles_start: None,
            reactor_count: 0,
            xdictionary_missing: true,
            has_data_store: false,
            entity: None,
        }
    }

    /// A viewport turned by 0.5 that freezes one layer, with `flags`.
    fn written(version: DwgVersion, flags: u32) -> Buffers {
        let (mut d, mut strings, mut h) = (BitWriter::new(), BitWriter::new(), BitWriter::new());
        d.bd3([297.0, 210.0, 0.0]).bd(554.0).bd(380.0);
        d.bd3([10.0, 20.0, 0.0]).bd3([0.0, 0.0, 1.0]);
        d.bd(0.5).bd(19000.0);
        d.bd(50.0).bd(0.0).bd(0.0).bd(0.0);
        d.rd2([8027.0, 17956.0]);
        d.rd2([0.0; 2]).rd2([10.0; 2]).rd2([10.0; 2]);
        d.bs(1000);
        if version >= DwgVersion::R2007 {
            d.bs(5);
            strings.text("");
        }
        d.bl(1).bl(flags);
        if version < DwgVersion::R2007 {
            d.code_page_text(b"");
        }
        d.rc(0).bit(true).bit(true);
        d.bd3([1.0, 2.0, 0.0])
            .bd3([0.0, 1.0, 0.0])
            .bd3([-1.0, 0.0, 0.0]);
        d.bd(0.0).bs(0);
        h.handle(5, LAYER).handle(5, OUTLINE);
        if version < DwgVersion::R2004 {
            h.handle(5, STATE);
        }
        Buffers::new(&d, &strings, &h)
    }

    fn read_one(version: DwgVersion, flags: u32) -> ViewportData {
        let b = written(version, flags);
        let mut s = b.streams_of(version);
        read(&mut s, &common(Vec::new()), &DwgLimits::default()).unwrap()
    }

    #[test]
    fn a_viewport_reads_in_every_form_from_r2000() {
        for version in [
            DwgVersion::R2000,
            DwgVersion::R2004,
            DwgVersion::R2007,
            DwgVersion::R2010,
            DwgVersion::R2018,
        ] {
            let data = read_one(version, LOCKED | CLIPPED);
            let v = &data.viewport;
            assert_eq!(
                (v.center, v.width, v.height),
                ([297.0, 210.0], 554.0, 380.0)
            );
            assert_eq!(
                (v.target, v.direction),
                ([10.0, 20.0, 0.0], [0.0, 0.0, 1.0])
            );
            assert_eq!((v.twist, v.view_height), (0.5, 19000.0));
            assert_eq!(v.view_center, [8027.0, 17956.0]);
            assert!(v.locked && v.on && !v.perspective, "{version:?}");
            assert_eq!(v.frozen, [DwgHandle(LAYER)]);
            assert_eq!(v.outline, Some(DwgHandle(OUTLINE)));
            let axes = [[1.0, 2.0, 0.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]];
            assert_eq!(v.ucs, Some(axes));
            let state = (version < DwgVersion::R2004).then_some(DwgHandle(STATE));
            assert_eq!(data.state, state);
        }
    }

    #[test]
    fn a_viewport_is_off_by_its_flag_or_by_its_record() {
        let on = |data: &ViewportData, pass: &Pass| match viewport(data, pass) {
            Ok(Shape::Viewport(v)) => v.on,
            _ => panic!("a viewport"),
        };
        let mut pass = Pass::default();
        assert!(!on(&read_one(DwgVersion::R2010, OFF), &pass));
        let data = read_one(DwgVersion::R2000, 0);
        assert!(on(&data, &pass));
        pass.viewports_on.insert(DwgHandle(STATE), false);
        assert!(!on(&data, &pass));
        // An outline that is named but not in use is none.
        assert_eq!(data.viewport.outline, None);
    }

    #[test]
    fn a_record_says_whether_its_viewport_is_on() {
        for on in [false, true] {
            let mut d = BitWriter::new();
            d.code_page_text(b"").bit(false).bs(0).bit(false).bit(on);
            let b = Buffers::new(&d, &BitWriter::new(), &BitWriter::new());
            let mut s = b.streams_of(DwgVersion::R14);
            assert_eq!(read_state(&mut s, &DwgLimits::default()), Ok(on));
        }
    }

    fn text(w: &mut BitWriter, text: &[u8]) {
        w.rc(0).rc(text.len() as u8).rc(0).rc(30);
        for b in text {
            w.rc(*b);
        }
    }

    fn point(w: &mut BitWriter, p: [f64; 3]) {
        w.rc(10).rd(p[0]).rd(p[1]).rd(p[2]);
    }

    /// An R14 viewport whose extended data is `name` and a view.
    fn r14(name: &[u8]) -> Result<ViewportData, DwgError> {
        let mut d = BitWriter::new();
        text(&mut d, name);
        d.rc(2).rc(0).rc(70).rs(16);
        point(&mut d, [10.0, 20.0, 0.0]);
        point(&mut d, [0.0, 0.0, 1.0]);
        for real in [0.5, 19000.0, 8027.0, 17956.0, 50.0, 0.0, 0.0] {
            d.rc(40).rd(real);
        }
        for int in [1, 100, 1, 0, 0, 0, 0, 0] {
            d.rc(70).rs(int);
        }
        text(&mut d, b"");
        d.rc(2).rc(0).rc(3).bits(LAYER, 64);
        d.rc(2).rc(1).rc(2).rc(1);
        let eed = EedBlock {
            app: DwgHandle(0x12),
            start: 0,
            bits: d.bit_len(),
        };
        d.bd3([297.0, 210.0, 0.0]).bd(554.0).bd(380.0);
        let mut h = BitWriter::new();
        h.handle(5, STATE);
        let b = Buffers::new(&d, &BitWriter::new(), &h);
        let mut s = b.streams_of(DwgVersion::R14);
        s.data.skip(eed.bits)?;
        read(&mut s, &common(vec![eed]), &DwgLimits::default())
    }

    #[test]
    fn an_r14_viewport_has_its_view_in_its_extended_data() {
        let data = r14(b"MVIEW").unwrap();
        let v = &data.viewport;
        assert_eq!(
            (v.center, v.width, v.height),
            ([297.0, 210.0], 554.0, 380.0)
        );
        assert_eq!(
            (v.target, v.direction),
            ([10.0, 20.0, 0.0], [0.0, 0.0, 1.0])
        );
        assert_eq!((v.twist, v.view_height), (0.5, 19000.0));
        assert_eq!(v.view_center, [8027.0, 17956.0]);
        assert!(v.perspective && v.on);
        assert_eq!(v.frozen, [DwgHandle(LAYER)]);
        assert_eq!(data.state, Some(DwgHandle(STATE)));
        assert!(r14(b"OTHER").is_err(), "no view to show");
    }

    #[test]
    fn a_viewport_that_cannot_be_is_damaged() {
        let mut data = read_one(DwgVersion::R2010, 0);
        data.viewport.view_height = 0.0;
        let shape = viewport(&data, &Pass::default());
        assert_eq!(shape, Err(Skipped::InvalidGeometry));
    }
}
