//! Streamed sync writes on the native engine. Each call applies one decoded
//! frame under the engine lock and releases it, so webview commands queue
//! between pages (tokio's mutex is fair) instead of waiting for the stream.

use super::access::EngineAccess;
use super::authority::AuthorityListener;
use super::{
    AffectedOperationsResultWire, EngineParts, EngineState, WriteResultWire, wire_write_result,
};
use cache_core::sync::{
    SyncApplied, SyncFailureKind, SyncLaneState, SyncRun, SyncStartArgs, SyncStateError,
    SyncStreamError, SyncStreamFailureClass, SyncWriteError,
};
use cache_core::value::EntityKey;
use soup_filter_cache_adapter::host_projections::{SoupSyncHooks, SyncClock};
use std::collections::BTreeSet;
use std::sync::{Arc, Weak};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Why a run did not complete (`SyncFailure` in `sync-protocol.ts`). Here,
/// not in the plugin's `sync` module, because the fuzzer compiles this
/// engine module without the plugin around it.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SyncFailure {
    /// Another run is in progress.
    Busy,
    /// This host cannot stream (no opener installed).
    Unsupported,
    /// Stopped by `sync_stop`, suspension, clear, or cache shutdown.
    Aborted,
    /// The server answered with a non-success status.
    Http {
        /// Response status.
        status: u16,
        /// The response's `Retry-After`, when it gave one in seconds.
        #[serde(rename = "retryAfterMs", skip_serializing_if = "Option::is_none")]
        retry_after_ms: Option<u64>,
    },
    /// The request failed, or the stream broke the contract or ended early.
    Stream {
        /// Diagnostic.
        message: String,
        /// What failed: the connection (`network`), a line or the contract
        /// (`decode`), the body ending without `end` (`truncated`), or the
        /// server's `end: error` (`server_end`).
        #[serde(skip_serializing_if = "Option::is_none")]
        class: Option<SyncStreamFailureClass>,
    },
    /// No response, or no response bytes, for the run's stall timeout.
    Stalled,
    /// Writing a frame into the cache failed.
    Write {
        /// Diagnostic.
        message: String,
    },
}

impl SyncFailure {
    /// The wire `kind`, for telemetry.
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::Unsupported => "unsupported",
            Self::Aborted => "aborted",
            Self::Http { .. } => "http",
            Self::Stream { .. } => "stream",
            Self::Stalled => "stalled",
            Self::Write { .. } => "write",
        }
    }
}

impl From<SyncStreamError> for SyncFailure {
    /// As `SyncStreamError::kind` says: a superseded run stops as on a stop.
    fn from(error: SyncStreamError) -> Self {
        let message = error.to_string();
        match error.kind() {
            SyncFailureKind::Aborted => Self::Aborted,
            SyncFailureKind::Stream(class) => Self::Stream { message, class },
            SyncFailureKind::Write => Self::Write { message },
        }
    }
}

/// The native run's clocks. Monotonic time counts from the run's start.
pub(crate) struct NativeClock {
    started: Instant,
}

impl SyncClock for NativeClock {
    fn monotonic_ms(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * 1_000.0
    }

    fn wall_clock_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| {
                i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
            })
    }
}

/// The native composition edge: the same projections as
/// `graphql_cache_hydrate` and `graphql_cache_delete_records`, and the
/// native clocks.
pub(crate) type NativeSyncHooks = SoupSyncHooks<NativeClock>;

/// Hooks for a run starting now.
pub(crate) fn native_sync_hooks() -> NativeSyncHooks {
    SoupSyncHooks(NativeClock {
        started: Instant::now(),
    })
}

/// What one applied frame changed, for webview notifications.
pub(crate) enum SyncPublication {
    /// Only sync state changed.
    Recorded,
    /// A page was hydrated; notify like a background hydration.
    Hydrated(HydratedPages),
    /// Records the server no longer lists were deleted; notify like
    /// `graphql_cache_delete_records`.
    Deleted {
        /// Revision and the operations that read the deleted records.
        affected: AffectedOperationsResultWire,
    },
    /// A calendar window was committed; notify like `graphql_cache_calendar_commit`.
    CalendarCommitted(WriteResultWire),
    /// A frame's write failed, possibly after committing part of it; notify
    /// like a write without change hints, so every view refreshes.
    WriteFailed {
        /// The engine's revision after the failure.
        revision: String,
    },
}

/// One or more hydrated pages, as one notification.
pub(crate) struct HydratedPages {
    /// The hydration write; for merged pages, the last one's revision.
    pub(crate) write: WriteResultWire,
    /// Quick Access buckets the pages changed.
    pub(crate) search_changed_buckets: BTreeSet<String>,
    /// The authority generation the pages were written under: webviews of
    /// that generation take the search hints instead of refreshing.
    pub(crate) authority_generation: Option<uuid::Uuid>,
}

impl HydratedPages {
    /// Folds a later page into these.
    pub(crate) fn merge(&mut self, later: Self) {
        self.write.revision_advanced |= later.write.revision_advanced;
        self.write.revision = later.write.revision;
        self.search_changed_buckets
            .extend(later.search_changed_buckets);
        // Pages of two generations vouch for neither.
        if self.authority_generation != later.authority_generation {
            self.authority_generation = None;
        }
    }
}

/// A frame that did not apply.
pub(crate) struct SyncApplyFailure {
    /// Why the run stops.
    pub(crate) failure: SyncFailure,
    /// What to publish before the run stops.
    pub(crate) publication: Option<SyncPublication>,
    /// True when the engine is about to physically reset on lock release, so
    /// coalesced pages from the wiped epoch must not be published after reset.
    pub(crate) discard_pending: bool,
}

impl From<SyncFailure> for SyncApplyFailure {
    fn from(failure: SyncFailure) -> Self {
        Self {
            failure,
            publication: None,
            discard_pending: false,
        }
    }
}

/// The engine as a streamed sync run holds it: without keeping it alive, so
/// shutting the cache down (app exit) never waits on a stream. Frames take
/// the foreground turn (`lock`): they keep FIFO order with commands and do
/// not supersede in-flight cache warming.
#[derive(Clone)]
pub(crate) struct WeakEngineHandle {
    inner: Weak<EngineAccess<EngineState>>,
    /// The handle's authority listener, told when a page starts a new
    /// authority generation.
    authority_listener: Option<Arc<AuthorityListener>>,
}

impl WeakEngineHandle {
    /// Starts a run at `started_at_ms`: its request carries every lane's saved
    /// state and, when it syncs calendars, the cache's calendar coverage.
    pub(crate) async fn sync_begin(
        &self,
        args: &SyncStartArgs,
        started_at_ms: f64,
    ) -> Result<SyncRun, SyncFailure> {
        let inner = self.inner.upgrade().ok_or(SyncFailure::Aborted)?;
        let mut state = inner.lock().await;
        state
            .engine_mut()
            .map_err(|message| SyncFailure::Write { message })?
            .sync_begin(args, started_at_ms)
            .await
            .map_err(|error| match error {
                SyncStateError::Stream(error) => error.into(),
                SyncStateError::Engine(error) => SyncFailure::Write {
                    message: error.to_string(),
                },
            })
    }

    /// Applies the oldest decoded frame of `run`: a few bounded engine
    /// writes at most. `None` when no frame is pending.
    pub(crate) async fn sync_apply_next(
        &self,
        run: &mut SyncRun,
        hooks: &NativeSyncHooks,
    ) -> Result<Option<SyncPublication>, SyncApplyFailure> {
        // The cache was shut down or replaced: the run stops with it.
        let inner = self.inner.upgrade().ok_or(SyncFailure::Aborted)?;
        let mut state = inner.lock().await;
        let has_recovery = state.recovery.is_some();
        let EngineParts { engine, ops, .. } = state
            .parts_mut()
            .map_err(|message| SyncFailure::Write { message })?;
        let generation = engine
            .authority_snapshot()
            .map(|authority| authority.generation);
        let applied = engine.sync_apply_next(run, hooks).await;
        // A page that binds the account of an authority that already holds a
        // policy gives it a new generation. Publish it before giving the
        // engine back, as hydration does, so no later notification goes out
        // ahead of it; only a change is published here.
        if let Some(listener) = &self.authority_listener
            && let Some(current) = engine.authority_snapshot()
            && generation != Some(current.generation)
        {
            listener(current);
        }
        let applied = match applied {
            Ok(applied) => applied,
            // A superseded run (the cache was cleared, reset or given a new
            // authority generation under it, or a page is for another account
            // than the cache's) stops without writing, as on a stop.
            Err(SyncWriteError::Stream(error)) => {
                return Err(SyncFailure::from(error).into());
            }
            // A write that fails may already have committed part of the
            // frame, so views refresh against the current revision rather
            // than miss it. If storage latched a physical reset and recovery
            // will replace the database on lock release, suppress the stale
            // revision notice so it cannot race ahead of or follow the reset.
            Err(error) => {
                let will_reset = has_recovery && engine.storage().latched_reason().is_some();
                return Err(SyncApplyFailure {
                    failure: SyncFailure::Write {
                        message: error.to_string(),
                    },
                    publication: (!will_reset).then(|| SyncPublication::WriteFailed {
                        revision: engine.current_revision().to_string(),
                    }),
                    discard_pending: will_reset,
                });
            }
        };
        let authority_generation = engine
            .authority_snapshot()
            .map(|authority| authority.generation);
        Ok(applied.map(|applied| match applied {
            SyncApplied::Recorded => SyncPublication::Recorded,
            SyncApplied::Hydrated { result, .. } => SyncPublication::Hydrated(HydratedPages {
                write: wire_write_result(ops, result.write_result),
                search_changed_buckets: result.search_changed_buckets,
                authority_generation,
            }),
            SyncApplied::Deleted { affected, .. } => SyncPublication::Deleted {
                affected: AffectedOperationsResultWire {
                    revision: affected.revision.to_string(),
                    affected_ops: ops.names(affected.value),
                },
            },
            SyncApplied::CalendarCommitted { result, .. } => {
                SyncPublication::CalendarCommitted(wire_write_result(ops, result))
            }
        }))
    }
}

impl super::EngineHandle {
    /// A handle that does not keep the engine alive.
    pub(crate) fn downgrade(&self) -> WeakEngineHandle {
        WeakEngineHandle {
            inner: Arc::downgrade(&self.inner),
            authority_listener: self
                .authority_listener
                .as_ref()
                .map(|(_, listener)| Arc::clone(listener)),
        }
    }

    /// Keeps sync runs from writing these records back: the app changed them
    /// outside the cache's writes. Holds the run in progress and a run that
    /// begins shortly after, until a run begun after the fence completes;
    /// also between runs, and does nothing only before the first run
    /// (`Engine::fence_sync_records`).
    pub async fn sync_fence(&self, keys: Vec<String>) {
        let keys: Vec<EntityKey<'static>> =
            keys.into_iter().map(|key| EntityKey(key.into())).collect();
        if let Some(engine) = self.inner.lock().await.engine.as_mut() {
            engine.fence_sync_records(&keys);
        }
    }

    /// Saved state of every lane that has run against this database, for
    /// the app's sync debug view. It takes the engine as a read (no turn):
    /// a run applies each frame under its own lock, so the read waits for at
    /// most the frame being applied, and the run's next frame waits for at
    /// most this one load of the lane table. It never touches the run.
    pub async fn sync_lane_states(&self) -> Result<Vec<SyncLaneState>, String> {
        self.inner
            .read()
            .await
            .engine()?
            .sync_lane_states()
            .await
            .map_err(|error| error.to_string())
    }
}
