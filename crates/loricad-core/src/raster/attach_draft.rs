//! The Attach Image dialog's fields.

use crate::{path_problem, Point, XrefPathType};

/// What the Attach Image dialog holds, and hands back on OK. A value left
/// `None` is asked in the drawing ("Specify On-screen").
#[derive(Clone, Debug, PartialEq)]
pub struct ImageAttachDraft {
    /// As typed: absolute, or relative to the drawing's folder.
    pub source_path: String,
    /// The definition's name; it defaults to the file's stem.
    pub name: String,
    pub path_type: XrefPathType,
    pub insertion: Option<Point>,
    pub scale: Option<f64>,
    /// Radians.
    pub rotation: Option<f64>,
}

impl ImageAttachDraft {
    /// Why the draft cannot be attached, or `None` when it can. The file
    /// itself is read when the command goes on.
    pub fn problem(&self) -> Option<String> {
        if self.source_path.trim().is_empty() {
            return Some(key!("Choose an image file.").to_owned());
        }
        if let Some(why) = path_problem(&self.source_path) {
            return Some(why.to_string());
        }
        if self.name.trim().is_empty() {
            return Some(key!("The image needs a name.").to_owned());
        }
        if self.scale.is_some_and(|s| !s.is_finite() || s <= 0.0) {
            return Some(key!("The scale factor must be above zero.").to_owned());
        }
        if self
            .insertion
            .is_some_and(|p| !p.x.is_finite() || !p.y.is_finite())
        {
            return Some(key!("The insertion point is not a finite point.").to_owned());
        }
        if self.rotation.is_some_and(|a| !a.is_finite()) {
            return Some(key!("The rotation angle is not a finite number.").to_owned());
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> ImageAttachDraft {
        ImageAttachDraft {
            source_path: "plan.png".to_owned(),
            name: "plan".to_owned(),
            path_type: XrefPathType::Relative,
            insertion: None,
            scale: None,
            rotation: None,
        }
    }

    #[test]
    fn a_complete_draft_is_fine_and_each_gap_is_named() {
        assert_eq!(draft().problem(), None);
        let mut d = draft();
        d.source_path = "  ".to_owned();
        assert!(d.problem().is_some_and(|why| why.contains("image")));
        let mut d = draft();
        d.name = " ".to_owned();
        assert!(d.problem().is_some());
        for scale in [0.0, -1.0, f64::NAN] {
            let mut d = draft();
            d.scale = Some(scale);
            assert!(d.problem().is_some(), "{scale}");
        }
        let mut d = draft();
        d.insertion = Some(Point::new(f64::INFINITY, 0.0));
        assert!(d.problem().is_some());
        let mut d = draft();
        d.rotation = Some(f64::NAN);
        assert!(d.problem().is_some());
    }
}
