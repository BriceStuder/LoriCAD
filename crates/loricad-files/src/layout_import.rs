//! What the DXF and DWG readers share about layouts: the size of a sheet, its
//! name, and the plot settings from the codes both formats store.

use loricad_core::{
    plot_settings::flags, PaperUnits, PlotArea, PlotRotation, PlotScale, PlotSettings, Point,
    ShadePlotMode, ShadePlotSettings, ShadeResolution, StandardScale, MIN_SHEET,
};

/// A4 landscape, for a layout whose size the file does not give.
pub(crate) const DEFAULT_SHEET: (f64, f64) = (297.0, 210.0);

/// The paper size in millimetres, else the size of the layout's limits (two
/// corners).
pub(crate) fn sheet_size(paper: [Option<f64>; 2], limits: [Option<f64>; 4]) -> Option<(f64, f64)> {
    let fits = |w: f64, h: f64| w >= MIN_SHEET && h >= MIN_SHEET;
    match (paper, limits) {
        ([Some(w), Some(h)], _) if fits(w, h) => Some((w, h)),
        (_, [Some(x0), Some(y0), Some(x1), Some(y1)]) if fits(x1 - x0, y1 - y0) => {
            Some((x1 - x0, y1 - y0))
        }
        _ => None,
    }
}

/// The name of a layout that comes after `count` others, made up when the
/// file gives none and changed when it is `taken`.
pub(crate) fn name(stored: &str, count: usize, taken: impl Fn(&str) -> bool) -> String {
    let mut name = if stored.trim().is_empty() {
        format!("Layout{}", count + 1)
    } else {
        stored.to_owned()
    };
    while taken(&name) {
        name.push_str(" (2)");
    }
    name
}

/// Where in the model a view is centred. Files give it from the `target`,
/// along the view's own axes, which the `twist` turns.
pub(crate) fn view_center(target: Point, center: Point, twist: f64) -> Point {
    let (s, c) = (-twist).sin_cos();
    Point::new(
        target.x + center.x * c - center.y * s,
        target.y + center.x * s + center.y * c,
    )
}

/// The warnings for viewports whose view is not a plan one, and for those
/// whose outline could not be used.
pub(crate) fn viewport_warnings(unsupported: usize, clipped: usize) -> Vec<String> {
    let mut warnings = Vec::new();
    if unsupported > 0 {
        warnings.push(format!(
            "Skipped {} that show a perspective or 3D view.",
            crate::plural(unsupported as u64, "viewport")
        ));
    }
    if clipped > 0 {
        warnings.push(format!(
            "{} with a non-rectangular outline came in as rectangles.",
            crate::plural(clipped as u64, "viewport")
        ));
    }
    warnings
}

/// The warning for `count` layouts whose plot settings were not all usable.
pub(crate) fn plot_settings_warning(count: usize) -> Option<String> {
    (count > 0).then(|| {
        format!(
            "{} had unsupported or damaged plot settings; safe defaults were used.",
            crate::plural(count as u64, "layout")
        )
    })
}

/// Plot settings as a file stores them, each `None` when it is missing.
#[derive(Default)]
pub(crate) struct Parsed {
    pub device: Option<String>,
    pub media: Option<String>,
    pub view: Option<String>,
    pub margins: [Option<f64>; 4],
    pub origin: [Option<f64>; 2],
    pub window: [Option<f64>; 4],
    pub custom_scale: [Option<f64>; 2],
    pub raw_flags: Option<i64>,
    pub units: Option<i64>,
    pub rotation: Option<i64>,
    pub area: Option<i64>,
    pub style_sheet: Option<String>,
    pub standard_scale: Option<i64>,
    pub shade_mode: Option<i64>,
    pub shade_resolution: Option<i64>,
    pub shade_dpi: Option<i64>,
    pub standard_value: Option<f64>,
    pub image_origin: [Option<f64>; 2],
    pub shade_handle: bool,
}

impl Parsed {
    /// Resolve optional values over LoriCAD's current defaults. The
    /// boolean says that an unsupported or damaged value was replaced.
    pub(crate) fn finish(self, width: f64, height: f64) -> (PlotSettings, bool) {
        let mut settings = PlotSettings::for_layout(width, height);
        let mut unsupported = self.shade_handle;
        if let Some(value) = self.device {
            settings.device_name = value;
        }
        if let Some(value) = self.media {
            settings.canonical_media_name = value;
        }
        for (slot, value) in settings.margins_mm.iter_mut().zip(self.margins) {
            if let Some(value) = value {
                *slot = value;
            }
        }
        settings.origin_mm =
            Point::new(self.origin[0].unwrap_or(0.0), self.origin[1].unwrap_or(0.0));
        settings.paper_units = match self.units.unwrap_or(1) {
            0 => PaperUnits::Inches,
            1 => PaperUnits::Millimeters,
            2 => PaperUnits::Pixels,
            _ => {
                unsupported = true;
                PaperUnits::Millimeters
            }
        };
        settings.rotation = match self.rotation.unwrap_or(0) {
            0 => PlotRotation::Degrees0,
            1 => PlotRotation::CounterClockwise90,
            2 => PlotRotation::Degrees180,
            3 => PlotRotation::Clockwise90,
            _ => {
                unsupported = true;
                PlotRotation::Degrees0
            }
        };
        let first = Point::new(self.window[0].unwrap_or(0.0), self.window[1].unwrap_or(0.0));
        let second = Point::new(self.window[2].unwrap_or(0.0), self.window[3].unwrap_or(0.0));
        settings.area = match self.area.unwrap_or(5) {
            0 => PlotArea::Display,
            1 => PlotArea::Extents,
            2 => PlotArea::Limits,
            3 => PlotArea::View(self.view.unwrap_or_default()),
            4 => PlotArea::Window { first, second },
            5 => PlotArea::Layout,
            _ => {
                unsupported = true;
                PlotArea::Layout
            }
        };
        let raw_flags = self.raw_flags.unwrap_or(i64::from(settings.flags));
        if !(0..=i64::from(u16::MAX)).contains(&raw_flags) {
            unsupported = true;
        } else {
            let raw_flags = raw_flags as u16;
            unsupported |= raw_flags & !flags::KNOWN != 0;
            settings.flags = raw_flags & flags::KNOWN;
        }
        let standard = self.standard_scale.unwrap_or(16);
        settings.scale = if settings.flags & flags::USE_STANDARD_SCALE != 0 {
            if !(0..=32).contains(&standard) {
                unsupported = true;
            }
            PlotScale::Standard {
                kind: if standard == 0 {
                    StandardScale::Fit
                } else {
                    StandardScale::Ratio(standard.clamp(1, 32) as u8)
                },
                value: self.standard_value.unwrap_or(1.0),
            }
        } else {
            PlotScale::Custom {
                paper_units: self.custom_scale[0].unwrap_or(1.0),
                drawing_units: self.custom_scale[1].unwrap_or(1.0),
            }
        };
        settings.style_sheet = self.style_sheet.unwrap_or_default();
        settings.shade = ShadePlotSettings {
            mode: match self.shade_mode.unwrap_or(0) {
                0 => ShadePlotMode::AsDisplayed,
                1 => ShadePlotMode::Wireframe,
                2 => ShadePlotMode::Hidden,
                3 => ShadePlotMode::Rendered,
                _ => {
                    unsupported = true;
                    ShadePlotMode::AsDisplayed
                }
            },
            resolution: match self.shade_resolution.unwrap_or(2) {
                0 => ShadeResolution::Draft,
                1 => ShadeResolution::Preview,
                2 => ShadeResolution::Normal,
                3 => ShadeResolution::Presentation,
                4 => ShadeResolution::Maximum,
                5 => ShadeResolution::Custom,
                _ => {
                    unsupported = true;
                    ShadeResolution::Normal
                }
            },
            custom_dpi: self.shade_dpi.unwrap_or(300).clamp(0, i64::from(u16::MAX)) as u16,
        };
        settings.paper_image_origin_mm = Point::new(
            self.image_origin[0].unwrap_or(0.0),
            self.image_origin[1].unwrap_or(0.0),
        );
        if !settings.is_valid() {
            unsupported = true;
            settings = PlotSettings::for_layout(width, height);
        }
        (settings, unsupported)
    }
}
