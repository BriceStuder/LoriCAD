//! Why a plot could not be made.

use crate::plot_plan::PlotValidationError;

/// Why a layout could not be plotted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlotError {
    NoLayout,
    /// A curve would need more points than allowed to stay within the
    /// plot's tolerance; plotting it coarser would not be faithful.
    TooDetailed,
    /// A hatch pattern would take more lines than the limits allow.
    HatchTooDense,
    /// The requested area depends on an application view OpenDraft does not persist.
    UnsupportedArea,
    /// The page setup cannot be plotted as it stands.
    Invalid(PlotValidationError),
    /// The plot would hold more paths or points than the limits allow.
    ResourceLimit,
}

impl std::fmt::Display for PlotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NoLayout => "there is no such layout to plot",
            Self::TooDetailed => {
                "an ellipse is too large to plot within 0.02 mm; plot a smaller part of it"
            }
            Self::HatchTooDense => "a hatch pattern is too dense to plot; increase its scale",
            Self::UnsupportedArea => {
                "Display and named-view plot areas are not available; use Layout, Extents or Window"
            }
            Self::Invalid(e) => return e.fmt(f),
            Self::ResourceLimit => "the plot is too large; plot a smaller area or fewer objects",
        })
    }
}
