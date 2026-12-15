//! Small wording helpers shared by messages.

use loricad_commands::Wording;
use loricad_ui::key;

/// "1 object", "3 objects", translated where it is shown.
pub fn objects(count: usize) -> Wording {
    Wording::count(count, key!("%{count} object"), key!("%{count} objects"))
}

/// "1 item", "3 items" (of an array), translated where it is shown.
pub fn items(count: usize) -> Wording {
    Wording::count(count, key!("%{count} item"), key!("%{count} items"))
}

/// "1 object", "3 objects", for text that is not translated. One copy for
/// every crate: `loricad_core::plural`.
pub use loricad_core::plural;

/// "1 array", "3 arrays", translated where it is shown.
pub fn arrays(count: usize) -> Wording {
    Wording::count(count, key!("%{count} array"), key!("%{count} arrays"))
}

/// "1 drawing", "3 drawings", translated where it is shown.
pub fn drawings(count: usize) -> Wording {
    Wording::count(count, key!("%{count} drawing"), key!("%{count} drawings"))
}

/// A wording in the language of the interface.
pub fn shown(wording: &Wording) -> String {
    wording.shown(&|text| loricad_ui::i18n::tr(text))
}

/// How long ago something was, in words: "just now", "5 minutes ago".
pub fn age_text(age: std::time::Duration) -> String {
    let minutes = age.as_secs() / 60;
    let ago = |n: u64, one: &str, many: &str| shown(&Wording::count(n as usize, one, many));
    match minutes {
        0 => rust_i18n::t!("just now").into_owned(),
        1..=59 => ago(
            minutes,
            key!("%{count} minute ago"),
            key!("%{count} minutes ago"),
        ),
        60..=1439 => ago(
            minutes / 60,
            key!("%{count} hour ago"),
            key!("%{count} hours ago"),
        ),
        _ => ago(
            minutes / 1440,
            key!("%{count} day ago"),
            key!("%{count} days ago"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::age_text;

    #[test]
    fn ages_read_naturally() {
        let secs = std::time::Duration::from_secs;
        assert_eq!(age_text(secs(20)), "just now");
        assert_eq!(age_text(secs(60)), "1 minute ago");
        assert_eq!(age_text(secs(5 * 60)), "5 minutes ago");
        assert_eq!(age_text(secs(60 * 60)), "1 hour ago");
        assert_eq!(age_text(secs(3 * 3600 + 100)), "3 hours ago");
        assert_eq!(age_text(secs(2 * 86400)), "2 days ago");
    }
}
