//! What the text commands remember between uses: the height of new text
//! (`TEXTSIZE`) and where its insertion point sits on its box, saved with the
//! user's settings.

use loricad_core::mtext::MTextAttachment;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Memory {
    pub height: f64,
    /// The height last typed in a scale zone, where it is one on paper.
    pub paper_height: f64,
    pub attachment: MTextAttachment,
    /// TEXTEDIT keeps asking for texts (Multiple) rather than ending after one.
    pub multiple: bool,
}

impl Memory {
    /// The height last typed: on paper (in a scale zone), or in the drawing.
    pub fn height_typed(&self, on_paper: bool) -> f64 {
        if on_paper {
            self.paper_height
        } else {
            self.height
        }
    }

    pub fn remember_height(&mut self, height: f64, on_paper: bool) {
        if on_paper {
            self.paper_height = height;
        } else {
            self.height = height;
        }
    }
}

impl Default for Memory {
    fn default() -> Self {
        DEFAULT
    }
}

const DEFAULT: Memory = Memory {
    height: 2.5,
    paper_height: 2.5,
    attachment: MTextAttachment::TopLeft,
    multiple: true,
};

const HEIGHT_KEY: &str = "text_height";
const PAPER_HEIGHT_KEY: &str = "text_paper_height";
const ATTACHMENT_KEY: &str = "text_attachment";
const MULTIPLE_KEY: &str = "text_edit_multiple";

/// Take the saved settings, keeping the default for anything missing or not
/// a sensible value.
pub fn load(storage: Option<&dyn eframe::Storage>) -> Memory {
    let mut m = DEFAULT;
    let Some(storage) = storage else { return m };
    let height = |key| {
        storage
            .get_string(key)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|h| h.is_finite() && *h > 0.0)
    };
    let attachment = storage
        .get_string(ATTACHMENT_KEY)
        .and_then(|v| v.parse::<i64>().ok())
        .and_then(MTextAttachment::from_code);
    m.height = height(HEIGHT_KEY).unwrap_or(m.height);
    m.paper_height = height(PAPER_HEIGHT_KEY).unwrap_or(m.paper_height);
    m.attachment = attachment.unwrap_or(m.attachment);
    m.multiple = storage
        .get_string(MULTIPLE_KEY)
        .and_then(|v| v.parse::<bool>().ok())
        .unwrap_or(m.multiple);
    m
}

pub fn save(m: &Memory, storage: &mut dyn eframe::Storage) {
    storage.set_string(HEIGHT_KEY, m.height.to_string());
    storage.set_string(PAPER_HEIGHT_KEY, m.paper_height.to_string());
    storage.set_string(ATTACHMENT_KEY, m.attachment.code().to_string());
    storage.set_string(MULTIPLE_KEY, m.multiple.to_string());
}

#[cfg(test)]
mod tests {
    use eframe::Storage;

    use super::*;

    #[derive(Default)]
    struct Saved(std::collections::HashMap<String, String>);

    impl eframe::Storage for Saved {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }

        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }

        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }

        fn flush(&mut self) {}
    }

    #[test]
    fn the_settings_survive_a_restart_and_bad_saved_values_are_ignored() {
        let kept = Memory {
            height: 7.5,
            paper_height: 3.5,
            attachment: MTextAttachment::BottomRight,
            multiple: false,
        };
        let mut saved = Saved::default();
        save(&kept, &mut saved);
        assert_eq!(load(Some(&saved)), kept);

        for (height, attachment) in [("-1", "0"), ("nan", "10"), ("x", "x"), ("0", "-3")] {
            let mut bad = Saved::default();
            bad.set_string(HEIGHT_KEY, height.to_owned());
            bad.set_string(ATTACHMENT_KEY, attachment.to_owned());
            assert_eq!(load(Some(&bad)), DEFAULT, "{height} {attachment}");
        }
    }
}
