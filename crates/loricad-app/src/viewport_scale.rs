//! The scales offered for layout viewports, and giving one to a viewport. The
//! list is the user's (a setting, the same for every drawing); its scales, like
//! every viewport scale shown or typed, are those read on the paper, so 1:25
//! is the same choice in a drawing in metres and in one in millimetres
//! (`Document::viewport_real_size`).

use loricad_canvas::Space;
use loricad_commands::Wording;
use loricad_core::{read_scale, same_scale, scale_label, InsertUnits, LayoutId, ViewportId};
use loricad_ui::key;

use crate::layouts::with_viewport;
use crate::state::AppState;

/// The list before the user changes it.
const STOCK: [&str; 14] = [
    "1:1", "1:2", "1:5", "1:10", "1:20", "1:25", "1:50", "1:100", "1:200", "1:500", "1:1000",
    "2:1", "5:1", "10:1",
];

/// The stock list, as the setting keeps it.
pub fn stock() -> Vec<String> {
    STOCK.map(str::to_owned).to_vec()
}

/// The scales of the setting in the order they are listed: 1:1 and the
/// reductions, then the enlargements. What is not a scale is left out.
pub fn listed(setting: &[String]) -> Vec<f64> {
    let mut scales: Vec<f64> = setting.iter().filter_map(|s| read_scale(s)).collect();
    let rank = |s: f64| {
        if s <= 1.0 {
            (false, 1.0 / s)
        } else {
            (true, s)
        }
    };
    scales.sort_by(|a, b| {
        let (a, b) = (rank(*a), rank(*b));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
    });
    scales.dedup_by(|a, b| same_scale(*a, *b));
    scales
}

/// What the ribbon's list asks for, in scales as they read on the paper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScaleEdit {
    Apply(f64),
    /// Put a scale in the list and apply it.
    Add(f64),
    Remove(f64),
}

/// The viewports the list acts on and what it shows of them.
#[derive(Clone, Debug, PartialEq)]
pub struct ScaleTarget {
    layout: LayoutId,
    /// Those whose scale can change.
    unlocked: Vec<ViewportId>,
    /// The scale they share, if they do.
    pub scale: Option<f64>,
    /// The drawing does not say its unit, so a unit counts as a millimetre.
    pub unitless: bool,
}

impl ScaleTarget {
    /// All of them are locked.
    pub fn locked(&self) -> bool {
        self.unlocked.is_empty()
    }
}

impl AppState {
    /// The viewport being worked in, or those selected on the sheet (a
    /// clipped one by its outline), or else the sheet's only one.
    pub fn scale_target(&self) -> Option<ScaleTarget> {
        let document = self.session().document();
        let layout = self.space().layout()?;
        let mut viewports = document.viewports(layout);
        match self.space() {
            Space::Viewport(_, active) => viewports.retain(|(id, _)| *id == active),
            _ if viewports.len() > 1 => {
                let picked = self.selection();
                viewports.retain(|(id, v)| {
                    picked.contains(id) || v.clip.is_some_and(|c| picked.contains(&c))
                });
            }
            _ => {}
        }
        let first = viewports.first()?.1.scale;
        let shared = viewports.iter().all(|(_, v)| same_scale(v.scale, first));
        Some(ScaleTarget {
            layout,
            unlocked: (viewports.iter())
                .filter(|(_, v)| !v.locked)
                .map(|(id, _)| *id)
                .collect(),
            scale: shared.then(|| first / document.viewport_real_size(layout)),
            unitless: document.units().insert == InsertUnits::UNITLESS,
        })
    }

    pub fn apply_scale_edit(&mut self, edit: ScaleEdit) {
        match edit {
            ScaleEdit::Apply(scale) => self.set_viewport_scale(scale),
            ScaleEdit::Add(scale) => {
                let mut scales = listed(&self.settings.viewport_scales);
                scales.push(scale);
                self.keep_scales(&scales);
                self.set_viewport_scale(scale);
            }
            ScaleEdit::Remove(scale) => {
                let mut scales = listed(&self.settings.viewport_scales);
                scales.retain(|s| !same_scale(*s, scale));
                self.keep_scales(&scales);
            }
        }
    }

    /// Make `scales` the user's list, for the ribbon and for the commands.
    fn keep_scales(&mut self, scales: &[f64]) {
        let labels: Vec<String> = scales.iter().map(|s| scale_label(*s)).collect();
        let scales = listed(&labels);
        self.settings.viewport_scales = scales.iter().map(|s| scale_label(*s)).collect();
        self.defaults()
            .viewport_scales
            .change(|kept| *kept = scales);
    }

    /// Give the target viewports `scale`, as it reads on the paper, in one
    /// undo step. Each keeps the model point at its middle.
    fn set_viewport_scale(&mut self, scale: f64) {
        let Some(target) = self.scale_target().filter(|t| !t.locked()) else {
            return;
        };
        let document = self.session().document();
        let stored = scale * document.viewport_real_size(target.layout);
        let changed: Vec<_> = (target.unlocked.iter())
            .filter(|id| {
                (document.viewport(**id))
                    .is_some_and(|v| v.given_scale.is_some() || !same_scale(v.scale, stored))
            })
            .filter_map(|id| Some((*id, with_viewport(document, *id, |v| v.give_scale(stored))?)))
            .collect();
        if !changed.is_empty() {
            self.interrupt_command();
            self.modify_rescaling("Viewport scale", changed);
        }
        self.set_message(Wording::new(
            key!("Viewport scale set to %{scale}"),
            &[("scale", &scale_label(scale))],
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::{Entity, Point};

    const METRES: i64 = 6;

    /// A 10 x 6 house on a new layout, in the drawing unit `unit`.
    fn house(unit: i64) -> (AppState, LayoutId) {
        let mut state = AppState::new();
        let mut units = state.units();
        units.insert = InsertUnits::from_code(unit).unwrap();
        state.set_units(units);
        state.add_entity(Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 6.0),
        });
        state.new_layout();
        let layout = state.space().layout().unwrap();
        (state, layout)
    }

    fn scales(state: &AppState, layout: LayoutId) -> Vec<f64> {
        let document = state.session().document();
        (document.viewports(layout).iter())
            .map(|(_, v)| v.scale)
            .collect()
    }

    fn add_viewport(state: &mut AppState, layout: LayoutId) -> ViewportId {
        let second = state.session().document().viewports(layout)[0].1.clone();
        let session = &mut state.docs[state.active].session;
        let _ = session.transaction("test", |tx| {
            crate::layout_cmd::add_viewport(tx, "test", layout, second);
            Ok::<(), ()>(())
        });
        state.session().document().viewports(layout)[1].0
    }

    #[test]
    fn a_scale_picked_is_the_one_on_the_paper_whatever_the_unit() {
        for (unit, stored) in [(METRES, 40.0), (5, 0.4), (4, 0.04), (0, 0.04)] {
            let (mut state, layout) = house(unit);
            let before = state.session().document().viewports(layout)[0].1.clone();
            state.apply_scale_edit(ScaleEdit::Apply(1.0 / 25.0));
            let after = state.session().document().viewports(layout)[0].1.clone();
            assert!((after.scale - stored).abs() < 1e-9, "unit {unit}");
            assert_eq!(after.view_center, before.view_center);
            let shown = state.scale_target().unwrap();
            assert_eq!(scale_label(shown.scale.unwrap()), "1:25");
            assert_eq!(shown.unitless, unit == 0);
            state.undo();
            assert_eq!(scales(&state, layout), [before.scale], "one undo step");
        }
    }

    #[test]
    fn a_new_layout_shows_the_drawing_at_a_scale_of_the_list() {
        let (state, _) = house(METRES);
        let shown = state.scale_target().unwrap().scale.unwrap();
        assert_eq!(scale_label(shown), "1:50", "10 x 6 m on an A4");
    }

    #[test]
    fn changing_the_unit_changes_the_scale_shown_not_the_view() {
        let (mut state, layout) = house(METRES);
        state.apply_scale_edit(ScaleEdit::Apply(1.0 / 100.0));
        let before = scales(&state, layout);
        let mut units = state.units();
        units.insert = InsertUnits::from_code(5).unwrap();
        state.set_units(units);
        assert_eq!(scales(&state, layout), before);
        let shown = state.scale_target().unwrap().scale.unwrap();
        assert_eq!(scale_label(shown), "1:1");
    }

    #[test]
    fn the_list_acts_on_the_only_viewport_or_on_those_selected() {
        let (mut state, layout) = house(METRES);
        let first = state.session().document().viewports(layout)[0].0;
        assert!(state.scale_target().is_some(), "the only one");
        let second = add_viewport(&mut state, layout);
        assert_eq!(state.scale_target(), None, "which of the two?");
        state.click_select(Some(second), false);
        state.apply_scale_edit(ScaleEdit::Apply(0.01));
        assert_eq!(scales(&state, layout), [20.0, 10.0]);
        state.click_select(Some(first), false);
        assert_eq!(state.scale_target().unwrap().scale, None, "they differ");
        state.apply_scale_edit(ScaleEdit::Apply(0.005));
        assert_eq!(scales(&state, layout), [5.0, 5.0]);
        state.enter_model();
        assert_eq!(state.scale_target(), None);
    }

    #[test]
    fn a_locked_viewport_shows_its_scale_and_keeps_it() {
        let (mut state, layout) = house(METRES);
        state.mspace();
        state.toggle_viewport_lock();
        let target = state.scale_target().unwrap();
        assert!(target.locked() && target.scale.is_some());
        let before = scales(&state, layout);
        state.apply_scale_edit(ScaleEdit::Apply(0.01));
        assert_eq!(scales(&state, layout), before);
    }

    #[test]
    fn scales_are_added_in_their_place_once_and_removed() {
        let (mut state, layout) = house(METRES);
        let labels = |s: &AppState| s.settings.viewport_scales.clone();
        assert_eq!(labels(&state), stock());
        state.apply_scale_edit(ScaleEdit::Add(1.0 / 75.0));
        state.apply_scale_edit(ScaleEdit::Add(1.0 / 75.0));
        let mut want = stock();
        want.insert(7, "1:75".into());
        assert_eq!(labels(&state), want);
        assert!((scales(&state, layout)[0] - 1000.0 / 75.0).abs() < 1e-9);
        assert_eq!(state.defaults().viewport_scales.get().len(), 15);
        state.apply_scale_edit(ScaleEdit::Remove(1.0 / 75.0));
        assert_eq!(labels(&state), stock());
    }

    #[test]
    fn a_setting_edited_by_hand_is_sorted_and_its_mistakes_left_out() {
        let setting = ["2:1", "1:50", "nope", "1/10", "50"].map(str::to_owned);
        let labels: Vec<String> = listed(&setting).into_iter().map(scale_label).collect();
        assert_eq!(labels, ["1:10", "1:50", "2:1", "50:1"]);
    }
}
