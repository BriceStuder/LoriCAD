//! The types of object every installed plugin declares, whether the plugin
//! runs or not: what lets the Properties panel name an object and show its
//! data with the plugin off.

use loricad_core::{Document, EntityId};

use super::object_decl::ObjectDecl;
use super::{Hub, Plugin};

/// One declared type.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectKind {
    pub plugin: String,
    /// The name the user knows the plugin by.
    pub plugin_name: String,
    /// `"<plugin>:<type>"`, kept for the rest of the run.
    pub id: &'static str,
    pub decl: ObjectDecl,
}

/// The declared types, in the order of the plugins and of their records.
#[derive(Clone, Debug, Default)]
pub struct Catalogue {
    kinds: Vec<ObjectKind>,
    stamp: usize,
}

/// The types `known` plugins declare, each with its plugin's id and name.
fn declared(known: &[Plugin]) -> impl Iterator<Item = (&str, &str, &ObjectDecl)> {
    known.iter().flat_map(|plugin| {
        let manifest = plugin.manifest.as_ref().ok();
        manifest
            .into_iter()
            .flat_map(|m| (m.object.iter()).map(|decl| (plugin.id.as_str(), m.name.as_str(), decl)))
    })
}

impl Catalogue {
    /// Follow the plugins `known`. Cheap when nothing changed.
    pub fn update(&mut self, known: &[Plugin], hub: &Hub) {
        let kept = self.kinds.iter();
        let kept = kept.map(|k| (k.plugin.as_str(), k.plugin_name.as_str(), &k.decl));
        if kept.eq(declared(known)) {
            return;
        }
        let kinds = declared(known).map(|(plugin, name, decl)| ObjectKind {
            plugin: plugin.to_owned(),
            plugin_name: name.to_owned(),
            id: hub.keep_text(&format!("{plugin}:{}", decl.object_type)),
            decl: decl.clone(),
        });
        self.kinds = kinds.collect();
        self.stamp += 1;
    }

    pub fn kinds(&self) -> &[ObjectKind] {
        &self.kinds
    }

    pub fn get(&self, id: &str) -> Option<&ObjectKind> {
        self.kinds.iter().find(|k| k.id == id)
    }

    /// What `id` is to the first plugin that gave it a declared type.
    pub fn of(&self, document: &Document, id: EntityId) -> Option<&ObjectKind> {
        if self.kinds.is_empty() || !document.has_ext() {
            return None;
        }
        let on: Vec<(&str, &str)> = document
            .ext_on(id)
            .filter_map(|(owner, entry)| Some((owner, entry.object_type.as_deref()?)))
            .collect();
        let mut kinds = self.kinds.iter();
        kinds.find(|k| on.contains(&(k.plugin.as_str(), k.decl.object_type.as_str())))
    }

    /// Which list this is: another after a change of the plugins.
    pub fn stamp(&self) -> usize {
        self.stamp
    }
}
