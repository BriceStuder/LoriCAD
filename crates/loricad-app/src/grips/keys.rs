//! Keys that answer a grip edit: a tap of Ctrl switches it (Stretch and
//! Lengthen, or Stretch and Add vertex), Delete removes the vertex of a
//! polyline's grip or straightens the arc of its middle grip.

use crate::state::AppState;

impl AppState {
    /// Ctrl while editing an end grip: switch between Stretch and Lengthen.
    /// Does nothing when the waiting prompt offers neither.
    pub fn cycle_grip_option(&mut self) {
        self.answer_grip_keyword(&["Lengthen", "Stretch", "Add vertex"]);
    }

    /// Delete while editing a polyline's grip: remove its vertex, or
    /// straighten its arc. False, and nothing done, when the prompt offers
    /// neither or something is being typed, which Delete then edits.
    pub fn delete_grip_vertex(&mut self) -> bool {
        let typing = !self.cmdline.input.is_empty()
            || !self.docs[self.active].dynamic_input.draft.is_empty();
        !typing && self.answer_grip_keyword(&["Remove vertex", "Convert to line"])
    }

    /// Answer the first of `labels` the waiting prompt offers.
    fn answer_grip_keyword(&mut self, labels: &[&str]) -> bool {
        let label = self.waiting().and_then(|ask| {
            ask.keywords
                .iter()
                .map(|k| k.label.as_str())
                .find(|l| labels.contains(l))
                .map(str::to_owned)
        });
        if let Some(label) = &label {
            self.answer_keyword(label);
        }
        label.is_some()
    }
}
