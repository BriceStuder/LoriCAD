//! The types of object every installed plugin declares, whether the plugin
//! runs or not: what lets the Properties panel name an object and show its
//! data with the plugin off.

use std::sync::Arc;

use loricad_core::{Document, EntityId, ExtEntry};
use serde_json::{Map, Value};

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

impl ObjectKind {
    /// What the plugin keeps on `id`, if the object is of this type to it.
    pub fn on<'a>(&self, document: &'a Document, id: EntityId) -> Option<&'a ExtEntry> {
        let entry = document.ext_entry(id, &self.plugin)?;
        (entry.object_type.as_deref() == Some(&self.decl.object_type)).then_some(entry)
    }
}

/// The data of `entry`, when it is a JSON object as declared fields need.
pub fn data_of(entry: &ExtEntry) -> Option<Map<String, Value>> {
    match serde_json::from_str(&entry.data) {
        Ok(Value::Object(map)) => Some(map),
        _ => None,
    }
}

/// The declared types, in the order of the plugins and of their records.
#[derive(Clone, Debug, Default)]
pub struct Catalogue {
    kinds: Arc<Vec<ObjectKind>>,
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
        self.kinds = Arc::new(kinds.collect());
        self.stamp += 1;
    }

    pub fn kinds(&self) -> &[ObjectKind] {
        &self.kinds
    }

    pub fn get(&self, id: &str) -> Option<&ObjectKind> {
        self.kinds.iter().find(|k| k.id == id)
    }

    /// What `id` is to the first plugin that gave it a declared type.
    pub fn of<'a>(&'a self, document: &'a Document, id: EntityId) -> Option<&'a ObjectKind> {
        self.all_of(document, id).next()
    }

    /// Every declared type `id` is of: one a plugin at most.
    pub fn all_of<'a>(
        &'a self,
        document: &'a Document,
        id: EntityId,
    ) -> impl Iterator<Item = &'a ObjectKind> {
        let any = document.has_ext() && document.ext_on(id).next().is_some();
        let kinds = if any { &self.kinds[..] } else { &[] };
        kinds.iter().filter(move |k| k.on(document, id).is_some())
    }

    /// Which list this is: another after a change of the plugins.
    pub fn stamp(&self) -> usize {
        self.stamp
    }
}
