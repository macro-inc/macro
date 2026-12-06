//! Which records a sync page leaves as a confirmed edit wrote them.

use crate::value::EntityKey;
use std::collections::HashMap;

#[cfg(test)]
mod test;

/// Longest a record fenced before a run began holds that run, in
/// milliseconds.
///
/// A held run skips the record on every page, so it can skip a newer change
/// another device made after the edit, and the lane's watermark still
/// advances to the run's pass start. The server's next catch-up of the lane
/// reads what changed since 10 minutes before that watermark
/// (`CATCH_UP_OVERLAP` in `soup_sync_stream`). A run held by a fence begins
/// at most this long after it, so its pass starts at most this long after
/// the edit, and the catch-up reaches back past the edit and brings what the
/// held run skipped. The bound must stay well under the overlap; the fence
/// only covers read-ahead and replica lag, which are seconds.
const CARRY_MS: i64 = 60_000;

/// Records server-confirmed edits wrote: a settled mutation's records, a
/// mutation response, records a host invalidated because they changed outside
/// the cache's writes ([`super::Engine::invalidate_keys`], a push), and
/// records the app fences after an edit made through REST
/// ([`super::Engine::fence_sync_records`]).
///
/// A page can be read on the server before an edit and applied after its
/// confirmation: the host reads ahead while the cache writes, and a stream
/// begun just after the edit can still read a replica that lags it. So the
/// run in progress leaves a fenced record as it is, and so does a run that
/// begins within [`CARRY_MS`] of the fence, until a run that began after the
/// fence completes (applies its `end`): the next run after that reads after
/// the edit and writes it. A record is fenced whether a run is live or not
/// (the pauses between a second pass's streams), from the first run on: with
/// the streamed sync off nothing is kept.
///
/// Fences are timed on the wall clock (Unix milliseconds), like the
/// watermark and overlap [`CARRY_MS`] is measured against. They come from
/// every confirmed write, not only the host's sync calls, so the fence reads
/// the clock itself instead of taking it from the host.
///
/// Runs are one at a time per engine, so the run that completes is the one
/// that began last.
#[derive(Debug, Default)]
pub(in crate::engine) struct SyncFence {
    /// A run has begun on this engine: edits are fenced from now on.
    recording: bool,
    /// Fenced before the latest run began, and recently enough to hold it:
    /// released once it completes. Each with when it was fenced.
    before_run: HashMap<EntityKey<'static>, i64>,
    /// Fenced since the latest run began, with when.
    since_run: HashMap<EntityKey<'static>, i64>,
}

/// The wall clock, in Unix milliseconds.
fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl SyncFence {
    /// Fences `keys` now; nothing before the first run.
    pub(in crate::engine) fn fence(&mut self, keys: impl IntoIterator<Item = EntityKey<'static>>) {
        self.fence_at(keys, now_ms());
    }

    fn fence_at(&mut self, keys: impl IntoIterator<Item = EntityKey<'static>>, at_ms: i64) {
        if self.recording {
            self.since_run
                .extend(keys.into_iter().map(|key| (key, at_ms)));
        }
    }

    /// Whether a sync page must leave `key` as it is.
    pub(in crate::engine) fn holds(&self, key: &EntityKey<'static>) -> bool {
        self.before_run.contains_key(key) || self.since_run.contains_key(key)
    }

    /// A run begins now: what was fenced within [`CARRY_MS`] is released once
    /// it completes, anything older at once.
    pub(in crate::engine) fn begin(&mut self) {
        self.begin_at(now_ms());
    }

    fn begin_at(&mut self, now_ms: i64) {
        self.recording = true;
        // A later fence of a record replaces its earlier one.
        let since_run = std::mem::take(&mut self.since_run);
        self.before_run.extend(since_run);
        // Also drops what a run that never completed carried. A clock that
        // stepped back makes a fence look younger, so it holds.
        self.before_run
            .retain(|_, at_ms| now_ms.saturating_sub(*at_ms) <= CARRY_MS);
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
