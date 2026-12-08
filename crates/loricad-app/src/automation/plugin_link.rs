//! Plugins' connections to the core. A plugin has a socket of its own, made
//! for it when it starts, and the socket decides who it is: whatever name the
//! program sends in its hello, it is the plugin the socket was made for, with
//! the scopes that plugin was given. Nothing it says can widen them.

use loricad_api::Scope;

use super::core::Link;
use super::grants::Grant;

/// Who a plugin's socket admits, and with what.
#[derive(Clone)]
pub(super) struct PluginSeat {
    pub(super) name: String,
    pub(super) scopes: Vec<Scope>,
    /// Where its commands' calls and steps meet, and which commands the
    /// running plugins have registered.
    pub(super) port: std::sync::Arc<crate::plugins::Port>,
    pub(super) hub: std::sync::Arc<crate::plugins::Hub>,
}

impl Link {
    /// A grant for a plugin's connection; its id and scopes.
    pub(super) fn register_plugin(
        &self,
        name: &str,
        scopes: &[Scope],
    ) -> Option<(u64, Vec<Scope>)> {
        let id = self
            .inner
            .next_grant
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let grant = Grant::for_plugin(name.to_owned(), scopes);
        let held = grant.scopes.clone();
        self.inner.grants.lock().ok()?.insert(id, grant);
        Some((id, held))
    }
}
