//! A dock tab a plugin asked for (`set_panel(..., tab=True)`): the plugin and
//! the panel's own names. They live as long as the program, so the tab stays
//! `Copy` like every other `PanelTab`, and are saved in the layout as text.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Which plugin panel a tab shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PluginTab {
    pub plugin: &'static str,
    pub panel: &'static str,
}

/// `text` for the rest of the run. Made when a plugin's tab is first offered,
/// when a layout is read and when the user presses Show, so a few small
/// strings a session; tabs compare by their text, not by address.
fn keep(text: &str) -> &'static str {
    Box::leak(text.to_owned().into_boxed_str())
}

impl PluginTab {
    pub fn new(plugin: &str, panel: &str) -> Self {
        Self {
            plugin: keep(plugin),
            panel: keep(panel),
        }
    }
}

impl Serialize for PluginTab {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (self.plugin, self.panel).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for PluginTab {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (plugin, panel) = <(String, String)>::deserialize(deserializer)?;
        Ok(PluginTab::new(&plugin, &panel))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_tab_is_saved_as_text_and_comes_back_the_same() {
        let tab = PluginTab::new("my-plugin", "tools");
        let text = ron::to_string(&tab).unwrap();
        let back: PluginTab = ron::from_str(&text).unwrap();
        assert_eq!(back, tab);
    }
}
