//! VPSCALE: a viewport's scale, typed. The annotations made in its scale zone
//! follow in the same undo step (`zone_follow`).

use loricad_commands::{Answer, Cancelled, Editor, Options, Wording};
use loricad_core::{read_scale, scale_label, LayoutId, ViewportId};
use loricad_ui::key;

use crate::defaults::EditorDefaults;
use crate::layouts::with_viewport;
use crate::zone_follow;

/// VPSCALE: set a viewport's scale from a ratio such as 1:50, as it reads on
/// the paper whatever the drawing's unit, keeping the model point at its
/// middle.
pub fn vpscale(ed: &mut Editor, layout: LayoutId, viewport: ViewportId) -> Result<(), Cancelled> {
    let state = ed.read(move |doc| {
        let vp = doc.viewport_on(layout, viewport)?;
        Some((vp.scale / doc.viewport_real_size(layout), vp.locked))
    })?;
    let Some((scale, locked)) = state else {
        return Ok(());
    };
    if locked {
        ed.say(key!("The viewport is locked; unlock it with VPLOCK."));
        return Ok(());
    }
    let shown = scale_label(scale);
    let text = ed.ask_string(
        Options::<String>::new(key!("Enter scale as paper:model, for example 1:50"))
            .default(shown.clone()),
    )?;
    let text = match text {
        Answer::Value(text) if text != shown => text,
        Answer::Value(_) | Answer::Enter => return Ok(()),
        Answer::Keyword(_) => return Err(Cancelled),
    };
    let Some(new_scale) = read_scale(&text) else {
        ed.say(Wording::new(
            key!("\"%{text}\" is not a scale."),
            &[("text", text.trim())],
        ));
        return Ok(());
    };
    let shown = ed.defaults().zones_shown.get();
    let said = ed.transaction("VPSCALE", move |tx| {
        let doc = tx.document();
        let stored = new_scale * doc.viewport_real_size(layout);
        let changed = with_viewport(doc, viewport, |v| v.give_scale(stored));
        Ok(changed.map(|e| zone_follow::modify(tx, "VPSCALE", vec![(viewport, e)], shown)))
    })?;
    match said {
        Some(lines) => lines.into_iter().for_each(|line| ed.say(line)),
        None => ed.say(key!("The viewport is gone.")),
    }
    Ok(())
}
