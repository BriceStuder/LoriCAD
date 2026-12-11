//! The status bar items plugins keep: a short text with a tooltip at the right
//! of the status bar, set again to change it.

use std::sync::Arc;

use loricad_api::plugin_ops::{
    StatusSetArgs, PANEL_ID_MAX, STATUS_ITEMS_MAX, STATUS_TEXT_MAX, STATUS_TIP_MAX,
};
use loricad_api::ApiError;

use super::{clean_name, refuse, Hub};
use crate::plugins::port::Port;

/// One item.
#[derive(Clone)]
pub struct StatusItem {
    pub port: Arc<Port>,
    pub id: String,
    pub text: String,
    pub tooltip: String,
    /// Run when clicked, in capitals.
    pub command: Option<String>,
}

impl Hub {
    /// Show or change the item `args.item` of `port`.
    pub fn status_set(&self, port: &Arc<Port>, args: StatusSetArgs) -> Result<(), ApiError> {
        let id = args.item.trim().to_string();
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if id.is_empty() || id.chars().count() > PANEL_ID_MAX || !id.chars().all(plain) {
            return Err(refuse(format!(
                "An item id is 1 to {PANEL_ID_MAX} letters, digits, - or _."
            )));
        }
        if args.text.chars().count() > STATUS_TEXT_MAX
            || args.tooltip.chars().count() > STATUS_TIP_MAX
        {
            return Err(refuse(format!(
                "A status item's text is at most {STATUS_TEXT_MAX} characters and its tooltip {STATUS_TIP_MAX}."
            )));
        }
        let command = args.command.as_deref().map(clean_name).transpose()?;
        let mut items = self.status.lock().unwrap_or_else(|e| e.into_inner());
        let known = items
            .iter()
            .position(|i| i.id == id && i.port.id == port.id);
        if known.is_none()
            && items.iter().filter(|i| i.port.id == port.id).count() >= STATUS_ITEMS_MAX
        {
            return Err(refuse(format!(
                "A plugin may have at most {STATUS_ITEMS_MAX} status bar items."
            )));
        }
        let item = StatusItem {
            port: Arc::clone(port),
            id,
            text: args.text,
            tooltip: args.tooltip,
            command,
        };
        match known {
            Some(i) => items[i] = item,
            None => items.push(item),
        }
        Ok(())
    }

    pub fn status_remove(&self, port: &Arc<Port>, id: &str) {
        let mut items = self.status.lock().unwrap_or_else(|e| e.into_inner());
        items.retain(|i| !(i.port.id == port.id && i.id == id));
    }

    /// The items to show, in the order they were first set.
    pub fn status_items(&self) -> Vec<StatusItem> {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(item: &str, text: &str) -> StatusSetArgs {
        StatusSetArgs {
            item: item.into(),
            text: text.into(),
            tooltip: String::new(),
            command: None,
        }
    }

    #[test]
    fn an_item_is_set_again_to_change_and_goes_with_its_plugin() {
        let hub = Hub::default();
        let port = Arc::new(Port::new("p", "P", false));
        hub.status_set(&port, set("a", "one")).unwrap();
        hub.status_set(&port, set("a", "two")).unwrap();
        let items = hub.status_items();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].text, "two");
        hub.status_remove(&port, "a");
        assert!(hub.status_items().is_empty());
        hub.status_set(&port, set("a", "x")).unwrap();
        hub.remove_port("p");
        assert!(hub.status_items().is_empty());
    }

    #[test]
    fn too_many_items_long_text_and_bad_names_are_refused() {
        let hub = Hub::default();
        let port = Arc::new(Port::new("p", "P", false));
        for i in 0..STATUS_ITEMS_MAX {
            hub.status_set(&port, set(&format!("i{i}"), "x")).unwrap();
        }
        assert!(hub.status_set(&port, set("more", "x")).is_err());
        assert!(hub.status_set(&port, set("i0", &"x".repeat(41))).is_err());
        assert!(hub.status_set(&port, set("bad id", "x")).is_err());
        let mut bad = set("i0", "x");
        bad.command = Some("9".into());
        assert!(hub.status_set(&port, bad).is_err());
    }
}
