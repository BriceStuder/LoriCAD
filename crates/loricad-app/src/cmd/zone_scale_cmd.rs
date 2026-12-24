//! ZONESCALE: the annotations chosen take the scale of the zone each lies in
//! and keep their size on paper: for one moved from a plan into a detail, or
//! drawn before there were zones. It is asked for, so it acts whether or not
//! the drawing sizes annotations by itself. What becomes of each is
//! `Document::annotations_fitted`.

use loricad_commands::{Cancelled, Editor, ModifyAttributes, ModifyEntities, Options, Wording};
use loricad_core::layout::Fitted;
use loricad_core::{same_scale, scale_label, EntityId, UnscaledSize, ZoneFitting};
use loricad_ui::key;

use crate::defaults::EditorDefaults;
use crate::zone_follow::{counted, left, resized};

pub fn zone_scale(ed: &mut Editor) -> Result<(), Cancelled> {
    if ed.read(|doc| doc.active_layout().is_some())? {
        ed.say(key!(
            "The scale zones are in the Model tab: go there, or work through a viewport."
        ));
        return Ok(());
    }
    if !ed.defaults().zones_shown.get() {
        ed.say(key!("Show the scale zones first."));
        return Ok(());
    }
    let ids = ed.pickset_or_select(key!("Select text, dimensions and leaders"))?;
    let mut fitting = fitted(ed, &ids, UnscaledSize::Drawing)?;
    if fitting.count() == 0 {
        ed.say(key!("No text, dimension or leader was selected."));
        return Ok(());
    }
    if fitting.unsure && ask_unscaled(ed, fitting.unscaled)? == UnscaledSize::Paper {
        fitting = fitted(ed, &ids, UnscaledSize::Paper)?;
    }
    let said = report(&fitting);
    if !fitting.fitted.is_empty() {
        ed.transaction("ZONESCALE", move |tx| {
            let (mut entities, mut attrs) = (Vec::new(), Vec::new());
            for next in fitting.fitted {
                entities.extend(next.entity.map(|entity| (next.id, entity)));
                attrs.push((next.id, next.attrs));
            }
            if !entities.is_empty() {
                tx.perform(ModifyEntities::new("ZONESCALE", entities));
            }
            tx.perform(ModifyAttributes::new("ZONESCALE", attrs));
            Ok(())
        })?;
    }
    said.into_iter().for_each(|line| ed.say(line));
    Ok(())
}

fn fitted(ed: &Editor, ids: &[EntityId], size: UnscaledSize) -> Result<ZoneFitting, Cancelled> {
    let ids = ids.to_vec();
    ed.read(move |doc| doc.annotations_fitted(&ids, size))
}

/// What the size of those that keep no scale stands for: nothing in the
/// drawing says whether 2.5 is wanted on paper or was drawn so.
fn ask_unscaled(ed: &Editor, count: usize) -> Result<UnscaledSize, Cancelled> {
    let options = Options::<String>::from_wording(Wording::count(
        count,
        key!("%{count} annotation has no scale. Its present size is that of the"),
        key!("%{count} annotations have no scale. Their present size is that of the"),
    ))
    .keyword("Drawing", "D")
    .keyword("Paper", "P")
    .default("Drawing".to_owned());
    Ok(match ed.ask_keyword(options)?.as_deref() {
        Some("Paper") => UnscaledSize::Paper,
        _ => UnscaledSize::Drawing,
    })
}

/// What became of the annotations, scale by scale, and why some are as they
/// were.
fn report(fitting: &ZoneFitting) -> Vec<Wording> {
    let mut scales: Vec<f64> = Vec::new();
    for next in &fitting.fitted {
        if !scales.iter().any(|s| same_scale(*s, next.scale)) {
            scales.push(next.scale);
        }
    }
    scales.sort_by(f64::total_cmp);
    let mut said = Vec::new();
    for scale in scales {
        let count = |wanted: fn(&Fitted) -> bool| {
            let here = |f: &&Fitted| same_scale(f.scale, scale) && wanted(f);
            fitting.fitted.iter().filter(here).count()
        };
        let label = scale_label(scale);
        said.extend(resized(count(|f| f.entity.is_some()), &label));
        said.extend(counted(
            count(|f| f.entity.is_none()),
            key!("%{count} annotation now at %{scale}, its size unchanged."),
            key!("%{count} annotations now at %{scale}, their size unchanged."),
            &[("scale", &label)],
        ));
    }
    said.extend(counted(
        fitting.already,
        key!("%{count} annotation already at the scale of its zone."),
        key!("%{count} annotations already at the scale of their zone."),
        &[],
    ));
    said.extend(counted(
        fitting.outside,
        key!("%{count} annotation unchanged: it is in no scale zone."),
        key!("%{count} annotations unchanged: they are in no scale zone."),
        &[],
    ));
    said.extend(left(fitting.locked, fitting.fixed));
    said.extend(counted(
        fitting.off_scale,
        key!("%{count} dimension unchanged: its overall scale is not that of its zone."),
        key!("%{count} dimensions unchanged: their overall scale is not that of their zone."),
        &[],
    ));
    said
}

#[cfg(test)]
#[path = "zone_scale_cmd_tests.rs"]
mod tests;
