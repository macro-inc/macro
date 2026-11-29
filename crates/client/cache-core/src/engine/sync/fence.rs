//! Which records a sync page leaves as a confirmed edit wrote them.

use crate::value::EntityKey;
use std::collections::HashSet;

#[cfg(test)]
mod test;

/// Records server-confirmed edits wrote: a settled mutation's records, a
/// mutation response, records a host invalidated because they changed outside
/// the cache's writes ([`super::Engine::invalidate_keys`], a push), and
/// records the app fences after an edit made through REST
/// ([`super::Engine::fence_sync_records`]).
///
/// A page can be read on the server before an edit and applied after its
/// confirmation: the host reads ahead while the cache writes, and a stream
/// begun just after the edit can still read a replica that lags it. So every
/// run leaves a fenced record as it is, until a run that began after the
/// fence completes (applies its `end`): the next run after that reads after
/// the edit and writes it. A record is fenced whether a run is live or not
/// (the pauses between a second pass's streams), from the first run on: with
/// the streamed sync off nothing is kept.
///
/// Runs are one at a time per engine, so the run that completes is the one
/// that began last.
#[derive(Debug, Default)]
pub(in crate::engine) struct SyncFence {
    /// A run has begun on this engine: edits are fenced from now on.
    recording: bool,
    /// Fenced before the latest run began: released once it completes.
    before_run: HashSet<EntityKey<'static>>,
    /// Fenced since the latest run began.
    since_run: HashSet<EntityKey<'static>>,
}

impl SyncFence {
    /// Fences `keys`; nothing before the first run.
    pub(in crate::engine) fn fence(&mut self, keys: impl IntoIterator<Item = EntityKey<'static>>) {
        if self.recording {
            self.since_run.extend(keys);
        }
    }

    /// Whether a sync page must leave `key` as it is.
    pub(in crate::engine) fn holds(&self, key: &EntityKey<'static>) -> bool {
        self.before_run.contains(key) || self.since_run.contains(key)
    }

    /// A run begins: what was fenced so far is released once it completes.
    pub(in crate::engine) fn begin(&mut self) {
        self.recording = true;
        let since_run = std::mem::take(&mut self.since_run);
        self.before_run.extend(since_run);
    }

    /// The latest run completed: it read after everything fenced before it
    /// began.
    pub(in crate::engine) fn complete(&mut self) {
        self.before_run.clear();
    }

    /// Forgets every record: the cache they were written to is gone.
    pub(in crate::engine) fn forget_all(&mut self) {
        self.before_run.clear();
        self.since_run.clear();
    }
}
