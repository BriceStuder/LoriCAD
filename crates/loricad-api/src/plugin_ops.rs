//! The operations only a plugin's own connection may use: registering a
//! command, waiting for the user to run it, and then, while it runs, asking
//! the user for points and numbers and adding entities. They are answered by
//! the connection itself (a plugin has a socket of its own), not through the
//! queue the other operations use, so they carry no scope of their own: a
//! plugin that may not change drawings is refused when it adds.

use serde::Deserialize;

use crate::entity::PointDto;
use crate::error::{ApiError, ErrorCode};
use crate::ids::WireId;
use crate::write::{NewEntity, Operation, Target};

pub const REGISTER_COMMAND: &str = "plugin.register_command";
pub const NEXT_CALL: &str = "plugin.next_call";
pub const PROMPT: &str = "plugin.prompt";
pub const ADD: &str = "plugin.add";
/// Add, patch, replace and delete entities, with the batch's operations.
pub const EDIT: &str = "plugin.edit";
pub const SAY: &str = "plugin.say";
pub const FINISH: &str = "plugin.finish";
pub const SUBSCRIBE: &str = "plugin.subscribe";
pub const EXT_GET: &str = "plugin.ext_get";
pub const EXT_SET: &str = "plugin.ext_set";

/// Most extension-data changes one command may make.
pub const EXT_SETS_MAX: usize = 10_000;

pub const FORM: &str = "plugin.form";
pub const STATUS_SET: &str = "plugin.status_set";
pub const STATUS_REMOVE: &str = "plugin.status_remove";

/// Status bar items one plugin may have, and the longest text and tooltip.
pub const STATUS_ITEMS_MAX: usize = 4;
pub const STATUS_TEXT_MAX: usize = 40;
pub const STATUS_TIP_MAX: usize = 200;
pub const PANEL_SET: &str = "plugin.panel_set";
pub const PANEL_REMOVE: &str = "plugin.panel_remove";
pub const PANEL_SHOW: &str = "plugin.panel_show";
pub const RIBBON_VISIBLE: &str = "plugin.ribbon_visible";

/// Panels one plugin may have, items in a panel, and the longest text, id and
/// title.
pub const PANELS_MAX: usize = 8;
pub const PANEL_ITEMS_MAX: usize = 100;
pub const PANEL_TEXT_MAX: usize = 2000;
pub const PANEL_ID_MAX: usize = 40;
pub const PANEL_TITLE_MAX: usize = 40;
/// Buttons on a form, and the longest button label (`LABEL_MAX`).
pub const FORM_BUTTONS_MAX: usize = 4;
/// Choices in a dropdown, and controls in a row.
pub const PANEL_OPTIONS_MAX: usize = 100;
pub const PANEL_ROW_MAX: usize = 8;

/// The events a plugin may subscribe to, and what each carries in `data`.
pub const EVENTS: &[&str] = &[
    // { document_id, title }
    "document.opened",
    // { document_id }
    "document.closed",
    // { document_id }: the drawing in view changed
    "document.activated",
    // { document_id }: it had unsaved changes and now has none
    "document.saved",
    // { document_id, count }: the selection of the drawing in view changed
    "selection.changed",
    // { name }: a command (any, a plugin's too) began or ended
    "command.started",
    "command.ended",
    // { panel, button }: a button in one of the plugin's own panels was pressed
    "panel.clicked",
    // { panel, item, value }: the user changed a control in one of the plugin's
    // own panels (a checkbox at once, a text field on Enter or when it loses
    // focus, a number or slider when the drag or the edit ends)
    "panel.changed",
    // { panel }: the user closed a panel that is a window
    "panel.closed",
    // { item }: a status bar item of the plugin that has no command was clicked
    "status.clicked",
    // { document_id, ids, more }: undo or redo touched objects carrying the
    // plugin's own data (they are not reviewed; `more` when there are others)
    "objects.undone",
];
/// Events kept for a plugin that is busy; the oldest go first.
pub const EVENTS_QUEUE_MAX: usize = 256;

/// Longest a `plugin.next_call` waits before answering "nothing yet".
pub const NEXT_CALL_WAIT_MAX_MS: u64 = 25_000;
/// Most commands one plugin may register, and the longest name and label.
pub const COMMANDS_MAX: usize = 32;
pub const NAME_MAX: usize = 32;
pub const LABEL_MAX: usize = 40;
/// Most entities a command may have added, and operations it may have made
/// with `plugin.edit`, before it finishes.
pub const ENTITIES_MAX: usize = 10_000;

/// Whether `operation` is one of these.
pub fn is_plugin_operation(operation: &str) -> bool {
    operation.starts_with("plugin.")
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterArgs {
    /// What the user types: letters, digits, `-` and `_`, starting with a
    /// letter; kept in capitals.
    pub name: String,
    /// What the undo list and the command line call it.
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NextCallArgs {
    /// How long to wait, at most (`NEXT_CALL_WAIT_MAX_MS`).
    #[serde(default)]
    pub wait_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubscribeArgs {
    /// Names from [`EVENTS`]. Replaces what the plugin subscribed to before.
    pub events: Vec<String>,
}

/// One line of a plugin's panel. A control's `value` is what it shows when
/// the panel is set; the user's changes are kept until the plugin sets a
/// different `value` for that id (see `Hub::panel_set`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PanelItem {
    Heading {
        text: String,
    },
    Text {
        text: String,
    },
    /// Pressing it tells the plugin `panel.clicked` with the panel and button ids.
    Button {
        id: String,
        label: String,
    },
    Separator,
    /// A caption and a read-only value beside it.
    Value {
        label: String,
        text: String,
    },
    /// A bar from 0 to 1; the label is optional.
    Progress {
        #[serde(default)]
        label: String,
        fraction: f64,
    },
    /// Changing it tells the plugin `panel.changed` with a boolean.
    Checkbox {
        id: String,
        label: String,
        #[serde(default)]
        value: bool,
    },
    /// Tells the plugin `panel.changed` with the text on Enter or when it loses focus.
    TextInput {
        id: String,
        label: String,
        #[serde(default)]
        value: String,
    },
    /// A number the user types or drags, kept between `min` and `max` when given.
    Number {
        id: String,
        label: String,
        #[serde(default)]
        value: f64,
        #[serde(default)]
        min: Option<f64>,
        #[serde(default)]
        max: Option<f64>,
    },
    Slider {
        id: String,
        label: String,
        value: f64,
        min: f64,
        max: f64,
    },
    /// One of `options`, reported as its text.
    Dropdown {
        id: String,
        label: String,
        options: Vec<String>,
        #[serde(default)]
        value: String,
    },
    /// Up to `PANEL_ROW_MAX` controls side by side. A row holds no row.
    Row {
        items: Vec<PanelItem>,
    },
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelSetArgs {
    /// The plugin's own name for the panel; setting it again replaces it.
    pub panel: String,
    pub title: String,
    pub items: Vec<PanelItem>,
    /// Give the panel a dock tab of its own instead of a section in Plugin Panels.
    #[serde(default)]
    pub tab: bool,
    /// Show it in a window of its own, over the drawing, that the user can move and
    /// close and that does not stop anything: the drawing and the command line keep
    /// working. Not with `tab`.
    #[serde(default)]
    pub window: bool,
}

/// An item a plugin keeps in the status bar, at the right: some text, with a
/// tooltip, that the plugin changes by setting it again.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatusSetArgs {
    /// The plugin's own name for it (the same rules as a panel id).
    pub item: String,
    pub text: String,
    #[serde(default)]
    pub tooltip: String,
    /// A command of the plugin to run when the item is clicked; without one
    /// the plugin is told `status.clicked`.
    #[serde(default)]
    pub command: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatusRemoveArgs {
    pub item: String,
}

/// A form: a dialog the app draws over the drawing for a running command, which
/// waits until the user presses a button or closes it. It holds the same items
/// as a panel except buttons (the form has its own).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormArgs {
    pub call_id: u64,
    pub title: String,
    pub items: Vec<PanelItem>,
    /// Left to right, the last one the default (Enter). Empty means OK and Cancel.
    #[serde(default)]
    pub buttons: Vec<String>,
}

/// Show or hide the plugin's own ribbon tab named `tab` (the title its
/// `[[ribbon]]` records give), or the panel it has on a usual tab of that title.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RibbonVisibleArgs {
    pub tab: String,
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelRemoveArgs {
    pub panel: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptKind {
    Point,
    Distance,
    /// Radians, counter-clockwise.
    Angle,
    Number,
    String,
    Keyword,
    /// An object, clicked; `kinds` limits which.
    Object,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromptArgs {
    pub call_id: u64,
    pub kind: PromptKind,
    pub message: String,
    /// Where a rubber band, a distance or an angle is measured from.
    #[serde(default)]
    pub base: Option<PointDto>,
    /// The words that may be answered (a keyword prompt).
    #[serde(default)]
    pub keywords: Vec<String>,
    /// The kinds of object an object prompt takes, by wire name; empty takes
    /// any (see `plugin_data_ops::kinds_of`).
    #[serde(default)]
    pub kinds: Vec<String>,
    /// Used when the user presses Enter: a number, a string, a keyword or a
    /// point, to suit the kind.
    #[serde(default)]
    pub default: Option<serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddArgs {
    pub call_id: u64,
    pub entities: Vec<NewEntity>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtGetArgs {
    pub call_id: u64,
    /// An object in the drawing, or (`client_ref`) one this command added.
    #[serde(default)]
    pub entity_id: Option<WireId>,
    #[serde(default)]
    pub client_ref: Option<String>,
}

impl ExtGetArgs {
    pub fn target(&self) -> Result<Target, ApiError> {
        target_of(self.entity_id, self.client_ref.as_deref())
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtSetArgs {
    pub call_id: u64,
    /// An object in the drawing, or (`client_ref`) one this command added.
    #[serde(default)]
    pub entity_id: Option<WireId>,
    #[serde(default)]
    pub client_ref: Option<String>,
    /// Any JSON, kept as text up to `loricad_core::EXT_VALUE_MAX`; `null`
    /// removes what the plugin kept.
    #[serde(default)]
    pub value: Option<serde_json::Value>,
    /// The plugin's name for what the object is; left out, the object keeps
    /// the type it has (see `plugin_data_ops::check_type`).
    #[serde(default, rename = "type")]
    pub object_type: Option<String>,
    /// The objects it refers to; left out, it keeps the references it has.
    #[serde(default)]
    pub refs: Option<crate::plugin_data_ops::RefLists>,
}

impl ExtSetArgs {
    pub fn target(&self) -> Result<Target, ApiError> {
        target_of(self.entity_id, self.client_ref.as_deref())
    }
}

/// Exactly one of an id and a name from this command.
fn target_of(entity_id: Option<WireId>, client_ref: Option<&str>) -> Result<Target, ApiError> {
    match (entity_id, client_ref) {
        (Some(entity_id), None) => Ok(Target::Id { entity_id }),
        (None, Some(client_ref)) => Ok(Target::Ref {
            client_ref: client_ref.to_owned(),
        }),
        _ => Err(ApiError::new(
            ErrorCode::InvalidArguments,
            "Give either entity_id or client_ref.",
        )),
    }
}

/// `plugin.edit`: the operations of `entities.apply_batch`, held with the
/// rest of the command's changes until it finishes.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditArgs {
    pub call_id: u64,
    pub operations: Vec<Operation>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SayArgs {
    pub call_id: u64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinishArgs {
    pub call_id: u64,
    /// Set when the plugin's function failed: nothing it added is kept, and
    /// the user is told.
    #[serde(default)]
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(json: serde_json::Value) -> ExtSetArgs {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn data_is_set_on_an_id_or_on_a_name_from_the_command_but_not_both() {
        let by_id = set(serde_json::json!({"call_id": 1, "entity_id": "7", "value": 1}));
        assert_eq!(
            by_id.target().unwrap(),
            Target::Id {
                entity_id: WireId(7)
            }
        );
        let by_ref = set(serde_json::json!({"call_id": 1, "client_ref": "r1"}));
        assert_eq!(
            by_ref.target().unwrap(),
            Target::Ref {
                client_ref: "r1".into()
            }
        );
        let both = set(serde_json::json!({"call_id": 1, "entity_id": "7", "client_ref": "r1"}));
        assert!(both.target().is_err());
        assert!(set(serde_json::json!({"call_id": 1})).target().is_err());
    }
}
