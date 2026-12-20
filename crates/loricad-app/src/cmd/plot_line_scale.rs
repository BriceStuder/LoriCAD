//! What -PLOT asks about how big the plot is: the paper unit and the scale,
//! or only whether an area is fitted, for a layout that is always in mm.

use loricad_commands::{Cancelled, Editor, Options};
use loricad_core::plot_input::{parse_scale, scale_text};
use loricad_core::{plot_settings::flags, PaperUnits, PlotArea, PlotScale, StandardScale};
use loricad_ui::key;

use crate::layouts::PageDraft;
use crate::plot_line::{set_flag, text_or, yes_no};
use crate::plot_line_said::{refuse, NOT_A_SCALE};

pub(crate) fn ask_paper_units(ed: &Editor, draft: &mut PageDraft) -> Result<(), Cancelled> {
    let now = match draft.plot.paper_units {
        PaperUnits::Inches => "Inches",
        _ => "Millimeters",
    };
    let units = Options::<String>::new(key!("Enter paper units"))
        .keyword("Inches", "I")
        .keyword("Millimeters", "M")
        .default(now.to_owned());
    draft.plot.paper_units = match ed.ask_keyword(units)?.as_deref().unwrap_or(now) {
        "Inches" => PaperUnits::Inches,
        _ => PaperUnits::Millimeters,
    };
    Ok(())
}

fn set_scale(draft: &mut PageDraft, scale: PlotScale) {
    let standard = matches!(scale, PlotScale::Standard { .. });
    set_flag(&mut draft.plot, flags::USE_STANDARD_SCALE, standard);
    draft.plot.scale = scale;
}

pub(crate) fn ask_scale(ed: &Editor, draft: &mut PageDraft) -> Result<(), Cancelled> {
    let question = if draft.plot.paper_units == PaperUnits::Inches {
        key!("Enter plot scale (plotted inches=drawing units)")
    } else {
        key!("Enter plot scale (plotted millimeters=drawing units)")
    };
    loop {
        let shown = scale_text(&draft.plot.scale);
        let answer = text_or(ed, question, &shown, Some(("Fit", "F")))?;
        match parse_scale(&answer) {
            Some(scale) => {
                set_scale(draft, scale);
                return Ok(());
            }
            None => refuse(ed, NOT_A_SCALE, &answer),
        }
    }
}

/// A layout in mm is plotted 1:1; an area of it can be fitted to the paper.
pub(crate) fn ask_fit(ed: &Editor, draft: &mut PageDraft) -> Result<(), Cancelled> {
    let fitted = draft.plot.scale.ratio().is_none();
    let area = draft.plot.area != PlotArea::Layout;
    let scale = if area && yes_no(ed, key!("Fit the plot to the paper?"), fitted)? {
        PlotScale::Standard {
            kind: StandardScale::Fit,
            value: 1.0,
        }
    } else {
        PlotScale::ONE_TO_ONE
    };
    set_scale(draft, scale);
    Ok(())
}
