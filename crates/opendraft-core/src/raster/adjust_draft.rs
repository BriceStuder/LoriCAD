//! The Image Adjust dialog's fields.

use super::image::NEUTRAL_LEVEL;

/// What the Image Adjust dialog holds: the levels, and the picture they are
/// for (its saved path, so the dialog can show a preview).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageAdjustDraft {
    pub file: String,
    pub brightness: u8,
    pub contrast: u8,
}

impl ImageAdjustDraft {
    /// Why the levels cannot be used, or `None` when they can.
    pub fn problem(&self) -> Option<String> {
        if self.brightness > 100 || self.contrast > 100 {
            return Some(key!("Brightness and contrast must be between 0 and 100.").to_owned());
        }
        None
    }

    /// Whether both levels are back at what leaves a picture as it is.
    pub fn is_neutral(&self) -> bool {
        self.brightness == NEUTRAL_LEVEL && self.contrast == NEUTRAL_LEVEL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_above_100_are_refused_and_50_50_is_neutral() {
        let draft = |brightness, contrast| ImageAdjustDraft {
            file: "plan.png".to_owned(),
            brightness,
            contrast,
        };
        assert_eq!(draft(0, 100).problem(), None);
        assert!(draft(101, 50).problem().is_some());
        assert!(draft(50, 101).problem().is_some());
        assert!(draft(50, 50).is_neutral());
        assert!(!draft(51, 50).is_neutral());
    }
}
