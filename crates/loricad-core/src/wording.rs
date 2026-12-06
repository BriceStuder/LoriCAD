//! Wording helpers shared by every crate.

/// "1 object", "3 objects": a count and a regular noun, for text that is not
/// translated (warnings, notes, tool results). Text the user reads in the
/// interface counts with `Wording::count` instead.
pub fn plural(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::plural;

    #[test]
    fn plural_adds_s_except_for_one() {
        assert_eq!(plural(0, "object"), "0 objects");
        assert_eq!(plural(1, "object"), "1 object");
        assert_eq!(plural(2, "object"), "2 objects");
    }
}
