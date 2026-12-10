//! The ribbon buttons a plugin declares in `plugin.toml`, one `[[ribbon]]`
//! record for each:
//!
//! ```toml
//! [[ribbon]]
//! command = "RAYS"      # a command the plugin registers
//! label = "Rays"        # optional; the command's name when left out
//! tab = "Example"       # a built-in tab's title, or a new tab of the plugin's own
//! panel = "Shapes"      # optional; the plugin's name when left out
//! size = "large"        # "small" (the default) or "large"
//! after = "Draw"        # optional: a panel of that tab to sit after
//! when = "selection"    # optional, as for `[[menu]]`: "always" (default), "selection" or "nothing"
//! kinds = ["circle"]    # optional: only while everything selected is one of these
//! hidden = true         # optional: start hidden until the plugin shows the tab
//! ```
//!
//! A tab with no button showing is not in the ribbon, so a tab whose buttons
//! all carry `when` or `kinds` is a contextual tab.
//!
//! Nothing here is drawn: `ribbon.rs` places the records in the ribbon.

use serde::Deserialize;

use super::hub::clean_name;
use super::manifest::ManifestError;

/// Most buttons one plugin may declare, and the longest tab, panel and
/// `after` title.
pub const ITEMS_MAX: usize = 32;
pub const TITLE_MAX: usize = 24;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    /// A small icon and label, stacked three to a column.
    #[default]
    Small,
    /// A big icon over its label.
    Large,
}

/// One button.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RibbonItem {
    pub command: String,
    #[serde(default)]
    pub label: String,
    pub tab: String,
    #[serde(default)]
    pub panel: String,
    #[serde(default)]
    pub size: Size,
    #[serde(default)]
    pub after: String,
    #[serde(default)]
    pub when: super::menu_decl::When,
    #[serde(default)]
    pub kinds: Vec<String>,
    #[serde(default)]
    pub hidden: bool,
}

/// Why `items` cannot be used, as a sentence for the Plugins page.
pub fn check(items: &[RibbonItem]) -> Result<(), ManifestError> {
    if items.len() > ITEMS_MAX {
        return Err(ManifestError(format!(
            "A plugin may declare at most {ITEMS_MAX} ribbon buttons"
        )));
    }
    for item in items {
        if clean_name(&item.command).is_err() {
            return Err(ManifestError(format!(
                "The ribbon command \"{}\" is not a command name: letters, digits, - and _, starting with a letter",
                item.command
            )));
        }
        let long = |t: &str| t.chars().count() > TITLE_MAX;
        if item.tab.trim().is_empty() || long(&item.tab) || long(&item.panel) || long(&item.after) {
            return Err(ManifestError(format!(
                "A ribbon button needs a tab, and a tab, panel or after of at most {TITLE_MAX} characters"
            )));
        }
        super::menu_decl::check_when(item.when, &item.kinds)?;
        if item.label.chars().count() > loricad_api::plugin_ops::LABEL_MAX {
            return Err(ManifestError(format!(
                "A ribbon label is at most {} characters",
                loricad_api::plugin_ops::LABEL_MAX
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(command: &str, tab: &str) -> RibbonItem {
        RibbonItem {
            command: command.into(),
            label: String::new(),
            tab: tab.into(),
            panel: String::new(),
            size: Size::Small,
            after: String::new(),
            when: Default::default(),
            kinds: Vec::new(),
            hidden: false,
        }
    }

    #[test]
    fn records_are_read_with_their_defaults() {
        #[derive(Deserialize)]
        struct File {
            ribbon: Vec<RibbonItem>,
        }
        let text = "[[ribbon]]\ncommand = \"RAYS\"\ntab = \"Example\"\n\n[[ribbon]]\ncommand = \"STAR\"\ntab = \"Home\"\nsize = \"large\"\nafter = \"Draw\"\n";
        let file: File = toml::from_str(text).unwrap();
        assert_eq!(file.ribbon[0].size, Size::Small);
        assert_eq!(file.ribbon[1].size, Size::Large);
        assert_eq!(file.ribbon[1].after, "Draw");
        assert!(
            toml::from_str::<File>("[[ribbon]]\ncommand = \"A\"\ntab = \"T\"\nicon = \"x\"\n")
                .is_err()
        );
    }

    #[test]
    fn bad_records_are_refused() {
        assert!(check(&[item("rays", "Example")]).is_ok());
        assert!(check(&[item("1bad", "Example")]).is_err());
        assert!(check(&[item("ok", "")]).is_err());
        assert!(check(&[item("ok", &"x".repeat(25))]).is_err());
        let many: Vec<_> = (0..=ITEMS_MAX)
            .map(|n| item(&format!("c{n}"), "T"))
            .collect();
        assert!(check(&many).is_err());
    }

    #[test]
    fn when_kinds_and_hidden_are_read_and_checked() {
        #[derive(Deserialize)]
        struct File {
            ribbon: Vec<RibbonItem>,
        }
        let text = "[[ribbon]]\ncommand = \"A\"\ntab = \"T\"\nwhen = \"selection\"\nkinds = [\"circle\"]\nhidden = true\n";
        let file: File = toml::from_str(text).unwrap();
        assert!(file.ribbon[0].hidden);
        assert_eq!(file.ribbon[0].kinds, ["circle"]);
        assert!(check(&file.ribbon).is_ok());
        let mut bad = item("a", "T");
        bad.kinds = vec!["circel".into()];
        assert!(check(&[bad]).is_err());
    }
}
