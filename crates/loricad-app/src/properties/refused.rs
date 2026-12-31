//! What is said when a value typed in the panel will not do.

use loricad_ui::key;

use super::{is_level, Field};

/// The message for a value of `field` that was refused; `%{label}`, where it
/// has one, is the row's label.
pub fn refused(field: Field) -> &'static str {
    match field {
        Field::Oblique => key!("%{label} must be between -85 and 85 degrees"),
        _ if is_level(field) => key!("Brightness, contrast and fade must be between 0 and 100."),
        _ => key!("%{label} must be a number above zero"),
    }
}
