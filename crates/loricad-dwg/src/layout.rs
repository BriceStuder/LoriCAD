//! The LAYOUT objects (Open Design Specification §20.4.84): a tab's name and
//! place among the tabs, and the plot settings (§20.4.83) it starts with. The
//! block record of a space names its layout, so the handles are not needed.

use crate::database::Visit;
use crate::drawing::DwgEntity;
use crate::error::DwgError;
use crate::handles::DwgHandle;
use crate::limits::DwgLimits;
use crate::object::ObjectStreams;
use crate::pass::Pass;
use crate::types::{FixedType, ObjectKind};
use crate::version::DwgVersion;

/// How a tab plots, with the codes as the file stores them (those of the DXF
/// groups of `AcDbPlotSettings`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DwgPlotSettings {
    pub device: String,
    pub flags: u16,
    /// Left, bottom, right and top, in millimetres.
    pub margins: [f64; 4],
    /// The paper's width and height, in millimetres.
    pub paper: [f64; 2],
    pub media: String,
    pub origin: [f64; 2],
    pub units: u16,
    pub rotation: u16,
    pub area: u16,
    /// The window's two corners.
    pub window: [[f64; 2]; 2],
    /// The view plotted. Only files before R2004 name it here; later ones
    /// point to a record of the view table, which is not read.
    pub view: Option<String>,
    /// Paper units and drawing units of a scale that is not a standard one.
    pub custom_scale: [f64; 2],
    pub style_sheet: String,
    pub standard_scale: u16,
    pub standard_value: f64,
    pub image_origin: [f64; 2],
    /// Shaded plot mode, resolution and dots per inch (R2004 and later).
    pub shade: Option<[u16; 3]>,
}

/// A tab of the drawing: a layout with what is drawn on its sheet, or the
/// Model tab with its plot settings (and no entities: see
/// [`crate::Drawing::entities`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DwgLayout {
    pub is_model: bool,
    /// Empty for the one paper space of a file before R2000.
    pub name: String,
    pub tab: u32,
    /// `None` when the file says nothing about this sheet.
    pub plot: Option<DwgPlotSettings>,
    /// The lower-left and upper-right corners of the sheet's limits.
    pub limits: [[f64; 2]; 2],
    /// The layers hidden on the sheet, though not in its viewports.
    pub frozen: Vec<DwgHandle>,
    /// What is on the sheet, in drawing order.
    pub entities: Vec<DwgEntity>,
}

fn read_plot_settings(
    s: &mut ObjectStreams<'_>,
    limits: &DwgLimits,
) -> Result<DwgPlotSettings, DwgError> {
    let text_limit = limits.max_string_code_units;
    let before_r2004 = s.version() < DwgVersion::R2004;
    s.text(text_limit)?; // the page setup's name
    let device = s.text(text_limit)?;
    let flags = s.data.bs()?;
    let margins = [s.data.bd()?, s.data.bd()?, s.data.bd()?, s.data.bd()?];
    let paper = s.data.bd2()?;
    let media = s.text(text_limit)?;
    let origin = s.data.bd2()?;
    let (units, rotation, area) = (s.data.bs()?, s.data.bs()?, s.data.bs()?);
    let window = [s.data.bd2()?, s.data.bd2()?];
    let view = if before_r2004 {
        Some(s.text(text_limit)?)
    } else {
        None
    };
    let custom_scale = s.data.bd2()?;
    let style_sheet = s.text(text_limit)?;
    let standard_scale = s.data.bs()?;
    let standard_value = s.data.bd()?;
    let image_origin = s.data.bd2()?;
    let shade = if before_r2004 {
        None
    } else {
        Some([s.data.bs()?, s.data.bs()?, s.data.bs()?])
    };
    Ok(DwgPlotSettings {
        device,
        flags,
        margins,
        paper,
        media,
        origin,
        units,
        rotation,
        area,
        window,
        view,
        custom_scale,
        style_sheet,
        standard_scale,
        standard_value,
        image_origin,
        shade,
    })
}

/// The plot settings, the name, the place and the limits; the coordinate
/// system and the extents that follow are not used.
pub(crate) fn read_layout(
    s: &mut ObjectStreams<'_>,
    limits: &DwgLimits,
) -> Result<DwgLayout, DwgError> {
    let plot = read_plot_settings(s, limits)?;
    let name = s.text(limits.max_string_code_units)?;
    let tab = s.data.bl()?;
    s.data.bs()?; // flags
    s.data.bd3()?; // the coordinate system's origin
    Ok(DwgLayout {
        name,
        tab,
        plot: Some(plot),
        limits: [s.data.rd2()?, s.data.rd2()?],
        ..DwgLayout::default()
    })
}

/// Keeps a LAYOUT object. One that does not read leaves its sheet without a
/// name or a page setup, not the file unread.
pub(crate) fn store(v: &mut Visit<'_, '_>, limits: &DwgLimits, pass: &mut Pass) -> bool {
    let is_layout = match &v.kind {
        ObjectKind::Fixed(kind) => *kind == FixedType::Layout,
        ObjectKind::Class { dxf_name, .. } => dxf_name == "LAYOUT",
        _ => false,
    };
    if is_layout {
        if let Ok(layout) = read_layout(v.streams, limits) {
            pass.layouts.insert(v.handle, layout);
        }
    }
    is_layout
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{BitWriter, Buffers};

    /// An A3 sheet plotted as a layout at 1:1, its text given by `text`.
    fn written(shade: bool, mut text: impl FnMut(&mut BitWriter, &str)) -> BitWriter {
        let mut d = BitWriter::new();
        text(&mut d, "");
        text(&mut d, "DWG To PDF.pc3");
        d.bs(688);
        d.bd(5.0).bd(6.0).bd(7.0).bd(8.0).bd(420.0).bd(297.0);
        text(&mut d, "ISO_A3");
        d.bd(1.5).bd(2.5).bs(1).bs(0).bs(5);
        d.bd(10.0).bd(20.0).bd(30.0).bd(40.0);
        if !shade {
            text(&mut d, "Plan");
        }
        d.bd(1.0).bd(2.0);
        text(&mut d, "acad.ctb");
        d.bs(16).bd(1.0).bd(0.0).bd(0.0);
        if shade {
            d.bs(0).bs(2).bs(300);
        }
        text(&mut d, "A3 1-50");
        d.bl(2).bs(1).bd3([0.0; 3]);
        d.rd2([-5.0, -6.0]).rd2([415.0, 291.0]);
        d
    }

    fn check(layout: &DwgLayout) {
        assert_eq!((layout.name.as_str(), layout.tab), ("A3 1-50", 2));
        assert_eq!(layout.limits, [[-5.0, -6.0], [415.0, 291.0]]);
        let plot = layout.plot.as_ref().unwrap();
        assert_eq!(plot.device, "DWG To PDF.pc3");
        assert_eq!(plot.media, "ISO_A3");
        assert_eq!(plot.margins, [5.0, 6.0, 7.0, 8.0]);
        assert_eq!(plot.paper, [420.0, 297.0]);
        assert_eq!(plot.origin, [1.5, 2.5]);
        assert_eq!(plot.window, [[10.0, 20.0], [30.0, 40.0]]);
        assert_eq!(plot.custom_scale, [1.0, 2.0]);
        assert_eq!(plot.style_sheet, "acad.ctb");
        assert_eq!((plot.flags, plot.area), (688, 5));
    }

    #[test]
    fn a_layout_reads_with_its_text_apart_and_its_shade_settings() {
        let mut strings = BitWriter::new();
        let data = written(true, |_, t| {
            strings.text(t);
        });
        let buffers = Buffers::new(&data, &strings, &BitWriter::new());
        let layout = read_layout(&mut buffers.streams(), &DwgLimits::default()).unwrap();
        check(&layout);
        let plot = layout.plot.unwrap();
        assert_eq!((plot.view, plot.shade), (None, Some([0, 2, 300])));
    }

    #[test]
    fn an_r2000_layout_names_its_view_and_has_no_shade_settings() {
        let data = written(false, |d, t| {
            d.code_page_text(t.as_bytes());
        });
        let buffers = Buffers::new(&data, &BitWriter::new(), &BitWriter::new());
        let mut streams = buffers.streams_of(DwgVersion::R2000);
        let layout = read_layout(&mut streams, &DwgLimits::default()).unwrap();
        check(&layout);
        let plot = layout.plot.unwrap();
        assert_eq!((plot.view.as_deref(), plot.shade), (Some("Plan"), None));
    }
}
