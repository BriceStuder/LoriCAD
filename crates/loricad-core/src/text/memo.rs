//! A memory of recent layouts, so asking for the same text's geometry again
//! (every bounds query and every repaint does) costs a lookup, not a shaping
//! pass. It only remembers answers; the answer for a given text and style is
//! the same with or without it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::{layout_text, TextLayout};
use crate::mtext::MText;
use crate::text_style::{FontDescriptor, TextStyle};

/// Most entries kept. When it is full, the least recently used are let go
/// until a quarter of it is free again, so the texts in use stay.
const CAPACITY: usize = 512;

/// Everything layout reads, and nothing it does not (neither position nor
/// direction, so moving or rotating text keeps its layout). The contents only hold a marker where a field shows, so what each field shows
/// is part of the key too.
#[derive(PartialEq, Eq, Hash)]
struct Key {
    contents: String,
    fields: Vec<String>,
    numbers: [u64; 7],
    codes: [u8; 5],
    font: FontDescriptor,
}

impl Key {
    fn new(text: &MText, style: &TextStyle) -> Self {
        Self {
            contents: text.contents.clone(),
            fields: text.field_values(),
            numbers: [
                text.nominal_height.to_bits(),
                text.reference_width.to_bits(),
                text.reference_height.to_bits(),
                text.line_spacing.factor.to_bits(),
                style.width_factor.to_bits(),
                style.oblique_radians.to_bits(),
                style.stroke_weight.to_bits(),
            ],
            codes: [
                text.line_spacing.style.code(),
                text.flow.code() | u8::from(style.vertical) << 7,
                text.columns.kind as u8 | u8::from(text.single_line) << 7,
                text.attachment.code(),
                u8::from(style.backward || text.mirror.backward)
                    | u8::from(style.upside_down || text.mirror.upside_down) << 1,
            ],
            font: style.font.clone(),
        }
    }
}

/// The layouts, each with when it was last asked for.
#[derive(Default)]
struct Memory {
    entries: HashMap<Key, (Rc<TextLayout>, u64)>,
    clock: u64,
}

impl Memory {
    /// Let the least recently used go until three quarters of the room is
    /// left. Every entry has its own time, so exactly that many stay.
    fn make_room(&mut self) {
        let keep = CAPACITY * 3 / 4;
        let mut times: Vec<u64> = self.entries.values().map(|e| e.1).collect();
        let Some(cut) = times.len().checked_sub(keep) else {
            return;
        };
        let (_, oldest_kept, _) = times.select_nth_unstable(cut);
        let oldest_kept = *oldest_kept;
        self.entries.retain(|_, e| e.1 >= oldest_kept);
    }
}

thread_local! {
    static MEMORY: RefCell<Memory> = RefCell::new(Memory::default());
}

pub(crate) fn layout(text: &MText, style: &TextStyle) -> Rc<TextLayout> {
    let key = Key::new(text, style);
    MEMORY.with(|memory| {
        {
            let mut memory = memory.borrow_mut();
            memory.clock += 1;
            let now = memory.clock;
            if let Some(found) = memory.entries.get_mut(&key) {
                found.1 = now;
                return Rc::clone(&found.0);
            }
        }
        let made = Rc::new(layout_text(text, style));
        let mut memory = memory.borrow_mut();
        let now = memory.clock;
        if memory.entries.len() >= CAPACITY {
            memory.make_room();
        }
        memory.entries.insert(key, (Rc::clone(&made), now));
        made
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{DataField, FieldValue};
    use crate::mtext::marker;
    use crate::text_style::TextStyleId;
    use crate::Point;

    fn kept() -> usize {
        MEMORY.with(|m| m.borrow().entries.len())
    }

    #[test]
    fn a_full_memory_lets_go_of_the_oldest_and_keeps_the_text_in_use() {
        let style = TextStyle::new(TextStyleId(0), "Standard");
        let text = |n: usize| MText::new(Point::default(), 1.0, format!("t{n}"), TextStyleId(0));
        let in_use = text(0);
        let first = layout(&in_use, &style);
        for n in 1..CAPACITY * 2 {
            layout(&text(n), &style);
            // The text in use is asked for again on every repaint.
            assert!(Rc::ptr_eq(&first, &layout(&in_use, &style)), "lost at {n}");
            assert!(kept() <= CAPACITY);
        }
    }

    #[test]
    fn a_field_with_a_new_value_is_laid_out_again() {
        // A field followed by text: the contents stay `%<\_FldIdx 0>%m`
        // whatever the field shows, so the value must be part of the key.
        let style = TextStyle::new(TextStyleId(0), "Standard");
        let shows = |v: &str| DataField::new("AcVar", "x", Some(FieldValue::Text(v.into())));
        let mut text = MText::new(
            Point::default(),
            1.0,
            format!("{}m", marker(0)),
            TextStyleId(0),
        );
        text.fields.push(shows("100.5"));
        assert_eq!(*layout(&text, &style), layout_text(&text, &style));
        text.fields[0] = shows("120.25");
        assert_eq!(*layout(&text, &style), layout_text(&text, &style));
    }
}
