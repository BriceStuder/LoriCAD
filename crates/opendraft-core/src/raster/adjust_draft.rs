//! The Image Adjust dialog's fields.

use super::image::NEUTRAL_LEVEL;

/// What the Image Adjust dialog holds: the three levels, and the picture they are
/// for (its saved path, so the dialog can show a preview).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageAdjustDraft {
    pub file: String,
    pub brightness: u8,
    pub contrast: u8,
    pub fade: u8,
}

impl ImageAdjustDraft {
    /// Why the levels cannot be used, or `None` when they can.
    pub fn problem(&self) -> Option<String> {
        if self.brightness > 100 || self.contrast > 100 || self.fade > 100 {
            return Some(
                key!("Brightness, contrast and fade must be between 0 and 100.").to_owned(),
            );
        }
        None
    }

    /// Whether the levels are back at what leaves a picture as it is.
    pub fn is_neutral(&self) -> bool {
        self.brightness == NEUTRAL_LEVEL && self.contrast == NEUTRAL_LEVEL && self.fade == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_above_100_are_refused_and_50_50_is_neutral() {
        let draft = |brightness, contrast, fade| ImageAdjustDraft {
            file: "plan.png".to_owned(),
            brightness,
            contrast,
            fade,
        };
        assert_eq!(draft(0, 100, 100).problem(), None);
        assert!(draft(101, 50, 0).problem().is_some());
        assert!(draft(50, 101, 0).problem().is_some());
        assert!(draft(50, 50, 101).problem().is_some());
        assert!(draft(50, 50, 0).is_neutral());
        assert!(!draft(51, 50, 0).is_neutral());
        assert!(!draft(50, 50, 1).is_neutral());
    }
}
