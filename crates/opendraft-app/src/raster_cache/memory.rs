//! What the picture cache keeps in memory: letting textures go, replacing
//! their state, and the budget that decides which.

use std::collections::HashSet;

use opendraft_canvas::ImageKey;

use super::worker::Key;
use super::{Entry, RasterCache, State, IDLE_FRAMES, TEXTURE_BUDGET};

impl RasterCache {
    pub(super) fn remove(&mut self, key: Key) {
        if let Some(Entry {
            state: State::Ready { bytes, .. },
            ..
        }) = self.entries.remove(&key)
        {
            self.bytes = self.bytes.saturating_sub(bytes);
        }
    }

    pub(super) fn set_state(&mut self, key: Key, state: State) {
        let Some(entry) = self.entries.get_mut(&key) else {
            return;
        };
        let old = std::mem::replace(&mut entry.state, state);
        if let State::Ready { bytes, .. } = old {
            self.bytes = self.bytes.saturating_sub(bytes);
        }
        if let State::Ready { bytes, .. } = &entry.state {
            self.bytes += bytes;
        }
    }

    /// Let go of what `uid`'s images no longer name (a definition detached,
    /// unloaded, or its images erased).
    pub(super) fn retire(&mut self, uid: u64, wanted: &HashSet<ImageKey>) {
        let gone: Vec<Key> = self
            .entries
            .keys()
            .filter(|(u, id)| *u == uid && !wanted.contains(id))
            .copied()
            .collect();
        for key in gone {
            self.remove(key);
        }
        self.evicted
            .retain(|(u, id)| *u != uid || wanted.contains(id));
    }

    /// Over the budget: let go of the pictures not drawn lately, oldest first.
    pub(super) fn evict(&mut self) {
        if self.bytes <= TEXTURE_BUDGET {
            return;
        }
        let mut idle: Vec<(u64, Key)> = self
            .entries
            .iter()
            .filter(|(_, e)| {
                matches!(e.state, State::Ready { .. }) && e.last_used + IDLE_FRAMES < self.frame
            })
            .map(|(k, e)| (e.last_used, *k))
            .collect();
        idle.sort_unstable();
        for (_, key) in idle {
            if self.bytes <= TEXTURE_BUDGET {
                break;
            }
            self.remove(key);
            self.evicted.insert(key);
        }
    }
}
