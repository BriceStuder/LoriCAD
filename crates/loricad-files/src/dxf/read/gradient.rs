//! The gradients of an R2000 file, kept beside their hatches.

use std::collections::HashMap;

use super::{Importer, Record};
use crate::dxf::gradient_record::{bytes_of, decode, ENTRY, NAME};

impl Importer {
    /// Read each hatch's gradient, by the hatch's extension dictionary.
    pub(super) fn scan_gradients(&mut self, records: &[Record]) {
        let dictionaries: HashMap<_, _> = self
            .clips
            .entries_named(ENTRY)
            .map(|(dictionary, target)| (target, dictionary))
            .collect();
        if dictionaries.is_empty() {
            return;
        }
        for record in records.iter().filter(|record| record.name == "XRECORD") {
            let dictionary = record
                .text(5)
                .and_then(|handle| dictionaries.get(handle.to_ascii_uppercase().as_str()));
            let named = record
                .groups
                .iter()
                .position(|g| g.code == 102 && g.value == NAME);
            let (Some(dictionary), Some(named)) = (dictionary, named) else {
                continue;
            };
            let hex: String = record.groups[named + 1..]
                .iter()
                .take_while(|g| g.code == 1004)
                .map(|g| g.value.trim())
                .collect();
            if let Some(gradient) = bytes_of(&hex).and_then(|data| decode(&data)) {
                self.gradients.insert((*dictionary).to_owned(), gradient);
            }
        }
    }
}
