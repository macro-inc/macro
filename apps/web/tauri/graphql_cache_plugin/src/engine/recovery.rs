//! Runtime physical-reset recovery for latched `TursoStorage` failures.
//!
//! When a storage transaction leaves durability uncertain (or detects
//! corruption, full storage, or an invariant break), `TursoStorage` latches
//! `PhysicalResetRequired(reason)` and refuses every later storage call. This
//! module closes the latched handle under the exclusive engine lock, replaces
//! the physical files once per engine epoch, installs a fresh `Engine`, and
//! notifies the host so webviews record telemetry and resume syncing.

use super::{EngineState, OpInterner};
use cache_core::engine::Engine;
use cache_core::engine::authority::CacheAuthority;
use cache_core::meta::Schema;
use cache_core::record_selection::cache::RecordSelectionCache;
use cache_core::revision::CacheRevision;
use cache_turso::{PhysicalResetReason, TursoStorage, TursoStorageError};
use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

/// Consecutive physical resets without a committed write before recovery stops
/// replacing storage, matching the browser's relapse cap so a persistently
/// failing disk cannot loop wipes forever.
const MAX_CONSECUTIVE_RESETS: u32 = 10;

/// Result of one native physical-reset recovery attempt, handed to the plugin
/// so it can emit telemetry and webview invalidations.
#[derive(Debug)]
pub struct PhysicalResetOutcome {
    /// Monotonic native engine epoch that required physical replacement.
    pub epoch: u64,
    /// Latched reason reported by `TursoStorage`.
    pub reason: PhysicalResetReason,
    /// Whether closing, wiping, and reopening storage succeeded.
    pub recovered: bool,
    /// Revision of the replacement engine when `recovered` is true.
    pub revision: String,
    /// Registered operation ids active before replacement.
    pub affected_ops: Vec<String>,
    /// Fresh authority generation established on the replacement engine.
    pub authority: Option<CacheAuthority>,
}

/// Callback that replaces closed database files and opens a fresh store with
/// the supplied GraphQL schema.
pub type PhysicalResetReopen =
    Box<dyn Fn(&Arc<Schema>) -> Result<(TursoStorage, Arc<Schema>), String> + Send + Sync>;

/// Callback notified once per epoch after a physical-reset recovery attempt.
pub type PhysicalResetCallback = Box<dyn Fn(PhysicalResetOutcome) + Send + Sync>;

/// Callbacks that replace a closed native database and notify webviews.
pub struct PhysicalResetRecovery {
    /// Cache scope used to establish fresh authority after reopening.
    pub authority_scope: Option<String>,
    /// Physically deletes the closed database files and opens a fresh store
    /// with the supplied GraphQL schema.
    pub reopen: PhysicalResetReopen,
    /// Reports the reset attempt (once per epoch) and broadcasts cache reset
    /// events when `outcome.recovered` is true.
    pub on_reset: PhysicalResetCallback,
}

/// Maps `PhysicalResetReason` to `(reset_reason, open_outcome)` matching the
/// browser coordinator (`coordinator-router.ts`) and `cache-wasm` shell.
pub const fn reset_telemetry_fields(reason: PhysicalResetReason) -> (&'static str, &'static str) {
    match reason {
        PhysicalResetReason::Compatibility => ("namespace-mismatch", "reset-incompatible"),
        PhysicalResetReason::Corruption
        | PhysicalResetReason::Codec
        | PhysicalResetReason::Invariant
        | PhysicalResetReason::Integrity => ("integrity-failure", "reset-corrupt"),
        PhysicalResetReason::StorageFull => ("quota-failure", "reset-storage-uncertain"),
        PhysicalResetReason::TransactionOutcomeUncertain | PhysicalResetReason::Io => {
            ("storage-reset-required", "reset-storage-uncertain")
        }
    }
}

/// Polls a native `TursoStorage` future that completes synchronously on the
/// first poll. Returns `None` if it unexpectedly yields `Pending`.
fn poll_immediate<F: Future>(future: F) -> Option<F::Output> {
    let mut future = std::pin::pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut context) {
        Poll::Ready(output) => Some(output),
        Poll::Pending => None,
    }
}

impl EngineState {
    /// Runs on every exclusive lock release. Fast-paths to one atomic load
    /// when storage is healthy; when latched, performs at most one physical
    /// reset for the current epoch.
    pub(super) fn recover_if_latched(&mut self) {
        let Some(engine) = self.engine.as_ref() else {
            return;
        };
        let Some(reason) = engine.storage().latched_reason() else {
            // A write committed cleanly on the reopened engine: clear the
            // consecutive-reset counter so an unrelated fault later can recover.
            if self.consecutive_resets > 0 && engine.current_revision() > self.reset_base_revision {
                self.consecutive_resets = 0;
            }
            return;
        };

        let epoch = self.epoch;
        if self.reset_attempted_epoch == Some(epoch) {
            return;
        }
        if self.recovery.is_none() {
            return;
        }
        self.reset_attempted_epoch = Some(epoch);

        if self.consecutive_resets >= MAX_CONSECUTIVE_RESETS {
            tracing::error!(
                graphql_cache.epoch = epoch,
                graphql_cache.physical_reset_reason = ?reason,
                graphql_cache.consecutive_resets = self.consecutive_resets,
                "graphql cache reached consecutive physical reset limit; stopping recovery"
            );
            if let Some(recovery) = self.recovery.as_ref() {
                (recovery.on_reset)(PhysicalResetOutcome {
                    epoch,
                    reason,
                    recovered: false,
                    revision: CacheRevision::ZERO.to_string(),
                    affected_ops: Vec::new(),
                    authority: None,
                });
            }
            return;
        }

        let Some(old_engine) = self.engine.take() else {
            return;
        };
        let old_revision = old_engine.current_revision();
        let next_revision = old_revision.checked_successor().unwrap_or(old_revision);
        let schema = old_engine.schema_snapshot();
        let affected_ops = self.ops.all_names();
        let latched_error = TursoStorageError::PhysicalResetRequired(reason).to_string();

        // Close the old connection before deleting files on disk.
        let closed = old_engine.into_storage().try_close();
        if let Err(close_error) = closed {
            tracing::error!(
                graphql_cache.epoch = epoch,
                graphql_cache.physical_reset_reason = ?reason,
                error = %close_error,
                "graphql cache could not close latched storage before physical reset"
            );
            self.failed_reset_error = Some(latched_error);
            if let Some(recovery) = self.recovery.as_ref() {
                (recovery.on_reset)(PhysicalResetOutcome {
                    epoch,
                    reason,
                    recovered: false,
                    revision: CacheRevision::ZERO.to_string(),
                    affected_ops: Vec::new(),
                    authority: None,
                });
            }
            return;
        }

        let reopened = match self.recovery.as_ref() {
            Some(recovery) => (recovery.reopen)(&schema),
            None => return,
        };

        match reopened {
            Ok((storage, adopted_schema)) => {
                let mut fresh = Engine::with_schema(
                    storage,
                    self.hot_capacity
                        .filter(|c| *c > 0)
                        .map_or(cache_core::engine::DEFAULT_HOT_CAPACITY, |c| c as usize),
                    adopted_schema,
                )
                .with_initial_revision(next_revision)
                .with_optimistic_replay(soup_filter_cache_adapter::task_dependency::replay);
                let authority = self
                    .recovery
                    .as_ref()
                    .and_then(|recovery| recovery.authority_scope.as_deref())
                    .and_then(|scope| poll_immediate(fresh.current_authority(scope)))
                    .and_then(Result::ok);
                let revision = fresh.current_revision().to_string();
                self.engine = Some(fresh);
                self.ops = OpInterner::default();
                self.selections = RecordSelectionCache::default();
                self.mail_generation = soup_filter_cache_adapter::mail::new_generation();
                self.commits_shared.settle(&mut self.commits, || None);
                self.epoch = epoch + 1;
                self.reset_base_revision = next_revision;
                self.consecutive_resets += 1;
                self.failed_reset_error = None;
                if let Some(recovery) = self.recovery.as_ref() {
                    (recovery.on_reset)(PhysicalResetOutcome {
                        epoch,
                        reason,
                        recovered: true,
                        revision,
                        affected_ops,
                        authority,
                    });
                }
            }
            Err(reopen_error) => {
                tracing::error!(
                    graphql_cache.epoch = epoch,
                    graphql_cache.physical_reset_reason = ?reason,
                    error = %reopen_error,
                    "graphql cache physical reset failed to reopen storage"
                );
                self.failed_reset_error = Some(latched_error);
                if let Some(recovery) = self.recovery.as_ref() {
                    (recovery.on_reset)(PhysicalResetOutcome {
                        epoch,
                        reason,
                        recovered: false,
                        revision: CacheRevision::ZERO.to_string(),
                        affected_ops: Vec::new(),
                        authority: None,
                    });
                }
            }
        }
    }
}
