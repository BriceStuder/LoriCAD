//! Drawing-wide raster display settings: the frame, the screen quality and the
//! units an attached image is interpreted in (`RASTERVARIABLES`).

/// How the image frame is shown (`IMAGEFRAME`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFrameMode {
    /// Hidden, except during selection preview.
    Hidden = 0,
    /// Display and plot.
    DisplayAndPlot = 1,
    /// Display, but do not plot.
    DisplayOnly = 2,
}

impl ImageFrameMode {
    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(ImageFrameMode::Hidden),
            1 => Some(ImageFrameMode::DisplayAndPlot),
            2 => Some(ImageFrameMode::DisplayOnly),
            _ => None,
        }
    }
}

/// The screen quality images are shown at (`IMAGEQUALITY`); plots are always
/// high once plotting lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageQuality {
    Draft = 0,
    High = 1,
}

/// The drawing units for inserting images (`RASTERVARIABLES` group 72).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RasterUnits {
    None = 0,
    Millimeter = 1,
    Centimeter = 2,
    Meter = 3,
    Kilometer = 4,
    Inch = 5,
    Foot = 6,
    Yard = 7,
    Mile = 8,
}

impl RasterUnits {
    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(RasterUnits::None),
            1 => Some(RasterUnits::Millimeter),
            2 => Some(RasterUnits::Centimeter),
            3 => Some(RasterUnits::Meter),
            4 => Some(RasterUnits::Kilometer),
            5 => Some(RasterUnits::Inch),
            6 => Some(RasterUnits::Foot),
            7 => Some(RasterUnits::Yard),
            8 => Some(RasterUnits::Mile),
            _ => None,
        }
    }

    /// How many millimetres one of these units is, or `None` for unitless.
    pub fn millimetres(self) -> Option<f64> {
        match self {
            RasterUnits::None => None,
            RasterUnits::Millimeter => Some(1.0),
            RasterUnits::Centimeter => Some(10.0),
            RasterUnits::Meter => Some(1_000.0),
            RasterUnits::Kilometer => Some(1_000_000.0),
            RasterUnits::Inch => Some(25.4),
            RasterUnits::Foot => Some(304.8),
            RasterUnits::Yard => Some(914.4),
            RasterUnits::Mile => Some(1_609_344.0),
        }
    }
}

/// The drawing's raster display settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RasterSettings {
    pub frame: ImageFrameMode,
    pub quality: ImageQuality,
    /// `RASTERVARIABLES` group 72. `None` lets the app fall back to the
    /// drawing's insert units for attachment scale only.
    pub user_units: RasterUnits,
}

impl Default for RasterSettings {
    fn default() -> Self {
        RasterSettings {
            frame: ImageFrameMode::DisplayAndPlot,
            quality: ImageQuality::High,
            user_units: RasterUnits::None,
        }
    }
}
