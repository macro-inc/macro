//! Engine host: the cache engine + Turso storage behind an async mutex.
//!
//! `cache-core`'s `Storage` futures are `MaybeSend` — `Send` on native
//! targets — so the engine is driven directly from the tauri/tokio runtime;
//! the async mutex serializes commands the same way the browser worker's
//! queue does. Turso work completes immediately on its native synchronous IO
//! driver, so holding a runtime thread through it is fine.
//!
//! Operation ids cross the IPC boundary as strings (`"{clientId}:{urqlKey}"`)
//! so multiple webviews can register operations against the one shared
//! engine without collisions; they're interned to the engine's `u64` ids
//! internally — the same scheme as the `cache-wasm` shell.

use cache_core::deps::OpId;
use cache_core::engine::{
    BeginOptimisticWrite, CommitOptimisticWriteResult, DeferOptimisticWriteResult, Engine,
    HydrationScope, HydrationWriteResult, InitialClaimOutcome, NetworkWrite, NormalizedResponse,
    QueryRegistration, ReadResult, RollbackOptimisticWriteResult, WriteResult,
};
use cache_core::entity_resolver::EntityResolver;
use cache_core::link_patch::{OptimisticLinkPatch, QueryRevalidation};
use cache_core::normalize::RecordUpdates;
use cache_core::query_inspection::{CachedQueryInstance, CachedQueryVariant, QueryInspection};
use cache_core::queue::{
    ClaimedMutation, MutationClaimRequest, MutationClaimToken, MutationUpsertKind,
};
use cache_core::record_selection::{SelectedRecord, cache::RecordSelectionCache};
use cache_core::revision::CacheRevision;
use cache_core::search::{SearchPage, SearchRequest};
use cache_core::store::Storage;
use cache_core::value::EntityKey;
use cache_turso::{TursoStorage, TursoStorageCloseOutcome};
use serde::Serialize;
use soup_filter_cache_adapter::WritePassStep;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use uuid::Uuid;
mod abandon;
mod access;
pub use access::EngineTiming;
use access::{AccessGuard, EngineAccess};
mod authority;
mod commits;
mod idle;
mod recovery;
pub use authority::AuthorityTransitionWire;
pub use recovery::{PhysicalResetOutcome, PhysicalResetRecovery, reset_telemetry_fields};

mod calendar;
mod people;
mod soup;
mod sync;
pub use calendar::CalendarRangeResultWire;
pub use soup::{
    EntityFilterRequest, EntityFilterResult, LiveQueryResult, PredicateBaselineEntry,
    PredicateFilterResult,
};
pub use sync::SyncFailure;
pub(crate) use sync::{
    HydratedPages, NativeSyncHooks, SyncApplyFailure, SyncPublication, WeakEngineHandle,
    native_sync_hooks,
};

/// Mirrors `ReadResult` in `apps/web/src/lib/graphql-cache/protocol.ts`.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ReadResultWire {
    /// Fully answerable from cache.
    Hit {
        /// Denormalized response data.
        data: serde_json::Value,
    },
    /// Not answerable; the exchange forwards to the network.
    Miss,
}

/// Mirrors `WriteResult` in `apps/web/src/lib/graphql-cache/protocol.ts`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteResultWire {
    /// Optional complete displayed-window invalidation proofs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unchanged_views: Option<Vec<String>>,
    /// Effective scalar patches; absent when a query reread is required.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field_changes: Option<Vec<cache_core::field_changes::RecordFieldChange>>,
    /// Bindings omitted while preserving a server response.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub identity_errors: Vec<String>,
    /// Why a confirmed response's content was not written; nothing is
    /// applied from that response.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unwritable_response: Option<String>,
    /// Effective-view revision installed by this logical mutation.
    pub revision: String,
    /// Whether this write advanced `revision`.
    pub revision_advanced: bool,
    /// Known search changes for query responses; absent for conservative refreshes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_changed_buckets: Option<std::collections::BTreeSet<String>>,
    /// Entity keys whose records changed.
    pub changed: Vec<String>,
    /// Registered operation ids affected by the change (origin excluded).
    pub affected_ops: Vec<String>,
    /// True when the identity witness wiped and rebound the cache before
    /// this write (silent restart).
    pub reset: bool,
    /// Queries to fetch after successful optimistic settlement.
    pub revalidations: Vec<QueryRevalidation>,
    /// Stable caller identity on settlement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mutation_uuid: Option<String>,
    /// The engine wait and hold of a queued mutation's enqueue or commit,
    /// recorded on its `graphql.mutation_queue.*` span.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<EngineTiming>,
}

/// Internal hydration result used to fan out changes before returning only
/// the caller-visible projection across IPC.
pub struct HydrationWriteResultWire {
    /// Displayed windows proven unchanged by complete engine journal evidence.
    pub unchanged_views: Vec<String>,
    /// Quick Access buckets changed by hydration.
    pub search_changed_buckets: std::collections::BTreeSet<String>,
    /// Cache changes required for host notifications.
    pub write_result: WriteResultWire,
    /// Fields not marked `@cacheOnly`, or `None` when there are none.
    pub data: Option<serde_json::Value>,
}

/// Revision-qualified normalized record selection result.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordSelectionResultWire {
    /// Revision observed by record selection.
    pub revision: String,
    /// Selected normalized records.
    pub records: Vec<SelectedRecord>,
}

/// Revision-qualified affected operation ids.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AffectedOperationsResultWire {
    /// Revision installed by the invalidation or deletion.
    pub revision: String,
    /// Registered operation ids affected by the change.
    pub affected_ops: Vec<String>,
}

/// Result of durably enqueueing an optimistic mutation and attempting to
/// claim the strict queue head.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueOptimisticMutationResultWire {
    /// Optional email-only preimage, captured before the Trash's optimistic layer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email_trash_restore:
        Option<soup_filter_cache_adapter::mail::trash_restore::EmailTrashRestoreSnapshot>,
    /// Engine-assigned id; settle with commit/rollback. A string because JS
    /// numbers lose precision past 2^53 (same as the wasm shell).
    pub transaction_id: String,
    /// How the caller UUID changed the queue.
    pub upsert_kind: MutationUpsertKindWire,
    /// Visible composed-view changes caused by the new optimistic layer.
    #[serde(flatten)]
    pub result: WriteResultWire,
    /// Claim outcome determined before cache-change events are emitted.
    pub initial_claim: InitialMutationClaimWire,
}

/// Queue collision outcome serialized for the webview.
#[derive(Debug, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum MutationUpsertKindWire {
    /// A new UUID was appended.
    Inserted,
    /// A pending row was removed and replaced at the tail.
    ReplacedPending {
        /// Removed queue transaction.
        removed_transaction_id: String,
    },
    /// A live row was retained and superseded.
    AppendedAfterActive {
        /// Still-active queue transaction.
        active_transaction_id: String,
    },
}

impl From<MutationUpsertKind> for MutationUpsertKindWire {
    fn from(kind: MutationUpsertKind) -> Self {
        match kind {
            MutationUpsertKind::Inserted => Self::Inserted,
            MutationUpsertKind::ReplacedPending { removed_id } => Self::ReplacedPending {
                removed_transaction_id: removed_id.to_string(),
            },
            MutationUpsertKind::AppendedAfterActive { active_id } => Self::AppendedAfterActive {
                active_transaction_id: active_id.to_string(),
            },
        }
    }
}

/// Tagged outcome of the initial strict-head claim attempt.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum InitialMutationClaimWire {
    /// The strict queue head was durably leased.
    Claimed {
        /// Mutation request and lease metadata for the claimed head.
        mutation: ClaimedMutationWire,
    },
    /// The queue head is currently leased, deferred, or absent.
    NotRunnable,
    /// Enqueue succeeded, but the claim attempt failed.
    Failed {
        /// Diagnostic claim error.
        error: String,
    },
}

/// Claimed queue head returned to the JavaScript mutation runner.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaimedMutationWire {
    /// Opaque client correlation restored from the durable source.
    pub client_metadata: Option<serde_json::Value>,
    /// Durable mutation id.
    pub transaction_id: String,
    /// Caller coalescing UUID.
    pub uuid: String,
    /// Whether a newer current row superseded this request.
    pub superseded: bool,
    /// Whether settlement must recover a server identity before a replacement runs.
    pub requires_confirmation: bool,
    /// Claim generation required for settlement.
    pub lease_generation: String,
    /// GraphQL mutation document.
    pub query: String,
    /// Selected operation name.
    pub operation_name: Option<String>,
    /// Variables parsed from their durable canonical JSON representation.
    pub variables: serde_json::Value,
    /// Identity witness captured when the mutation was enqueued.
    pub identity: Option<String>,
    /// Number of network attempts including this claim.
    pub attempt_count: u32,
    /// Retryable server failures, excluding transport failures.
    pub server_failure_count: u32,
}

/// Tagged result of deferring or discarding a failed queue attempt.
#[derive(Debug, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum DeferOptimisticWriteResultWire {
    /// Retry state was retained normally.
    Deferred,
    /// A superseded row was discarded instead of retried.
    DiscardedSuperseded {
        /// Current transaction carrying the newer intent.
        replacement_transaction_id: String,
        /// Cache changes caused by discarding the old layer.
        #[serde(flatten)]
        result: WriteResultWire,
    },
}

/// Tagged result of committing a current or superseded queue attempt.
#[derive(Debug, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum CommitOptimisticWriteResultWire {
    /// Invalid response identity data permanently failed this attempt.
    Failed {
        /// Diagnostic for the cache error handler.
        error: String,
        /// Newer intent preserved when this attempt was superseded.
        #[serde(skip_serializing_if = "Option::is_none")]
        replacement_transaction_id: Option<String>,
        /// Cache changes caused by discarding the failed layer.
        #[serde(flatten)]
        result: WriteResultWire,
    },
    /// The current mutation committed normally.
    Committed {
        /// Cache changes caused by commit.
        #[serde(flatten)]
        result: WriteResultWire,
    },
    /// The response committed beneath a newer optimistic replacement.
    CommittedSuperseded {
        /// Current transaction carrying the newer intent.
        replacement_transaction_id: String,
        /// Cache changes caused by commit.
        #[serde(flatten)]
        result: WriteResultWire,
    },
}

/// Tagged result of permanently failing or superseding a queue attempt.
#[derive(Debug, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum RollbackOptimisticWriteResultWire {
    /// The current mutation permanently failed.
    RolledBack {
        /// Cache changes caused by rollback.
        #[serde(flatten)]
        result: WriteResultWire,
    },
    /// A superseded attempt was accepted and discarded.
    DiscardedSuperseded {
        /// Current transaction carrying the newer intent.
        replacement_transaction_id: String,
        /// Cache changes caused by discarding the old layer.
        #[serde(flatten)]
        result: WriteResultWire,
    },
}

/// Stride separating wire claim lease generations across native physical
/// resets so a claim issued before a reset can never match a reused queue row
/// ID and lease generation on the replacement database.
const CLAIM_GENERATION_EPOCH_STRIDE: u64 = 1 << 32;

impl ClaimedMutationWire {
    fn from_claimed(claimed: ClaimedMutation, claim_generation_base: u64) -> Result<Self, String> {
        let requires_confirmation = claimed.queued.requires_confirmation();
        let client_metadata = cache_core::queue::decode_optimistic_source(
            &claimed.queued.optimistic.optimistic_data_json,
        )?
        .client_metadata;
        let lease_generation = claimed
            .lease_generation
            .checked_add(claim_generation_base)
            .ok_or_else(|| "optimistic mutation lease generation overflow".to_string())?;
        let request = claimed.queued.mutation.request;
        Ok(Self {
            client_metadata,
            transaction_id: claimed.queued.id.to_string(),
            uuid: claimed.queued.uuid.to_string(),
            superseded: claimed.queued.superseded,
            requires_confirmation,
            lease_generation: lease_generation.to_string(),
            query: request.query,
            operation_name: request.operation_name,
            variables: serde_json::from_str(&request.variables_json).map_err(|e| e.to_string())?,
            identity: request.identity,
            attempt_count: claimed.queued.mutation.attempt_count,
            server_failure_count: claimed.queued.mutation.server_failure_count,
        })
    }
}

/// Bound on remembered torn-down client prefixes so retired-client tracking
/// stays O(1) even in long-lived native sessions with many reloads.
const MAX_RETIRED_CLIENTS: usize = 64;

/// Interns host-side string operation ids to engine `u64` ids.
#[derive(Default)]
struct OpInterner {
    by_name: HashMap<String, OpId>,
    by_id: HashMap<OpId, String>,
    retired_clients: std::collections::VecDeque<String>,
    next: OpId,
    /// Shared monotonic high-water mark of assigned `OpId`s so legacy
    /// untracked teardown can snapshot the boundary synchronously without
    /// acquiring the engine lock.
    watermark: Arc<std::sync::atomic::AtomicU64>,
}

impl OpInterner {
    fn with_watermark(watermark: Arc<std::sync::atomic::AtomicU64>) -> Self {
        Self {
            watermark,
            ..Self::default()
        }
    }

    fn is_retired(&self, op_name: &str) -> bool {
        let Some((client_id, _)) = op_name.split_once(':') else {
            return false;
        };
        self.retired_clients.iter().any(|id| id == client_id)
    }

    /// Interns `name` unless its client prefix was already torn down.
    fn intern_active(&mut self, name: &str) -> Option<OpId> {
        if self.is_retired(name) {
            return None;
        }
        if let Some(id) = self.by_name.get(name) {
            return Some(*id);
        }
        self.next += 1;
        let id = self.next;
        self.watermark
            .store(id, std::sync::atomic::Ordering::Release);
        self.by_name.insert(name.to_string(), id);
        self.by_id.insert(id, name.to_string());
        Some(id)
    }

    fn has_active(&self, name: &str, id: OpId) -> bool {
        self.by_name.get(name).copied() == Some(id)
    }

    fn remove(&mut self, name: &str) -> Option<OpId> {
        let id = self.by_name.remove(name)?;
        self.by_id.remove(&id);
        Some(id)
    }

    fn remove_client(&mut self, client_id: &str) -> Vec<OpId> {
        if !self.retired_clients.iter().any(|id| id == client_id) {
            if self.retired_clients.len() >= MAX_RETIRED_CLIENTS {
                self.retired_clients.pop_front();
            }
            self.retired_clients.push_back(client_id.to_owned());
        }
        let prefix = format!("{client_id}:");
        let matched: Vec<(String, OpId)> = self
            .by_name
            .iter()
            .filter(|(name, _)| name.starts_with(&prefix))
            .map(|(name, id)| (name.clone(), *id))
            .collect();
        let mut removed = Vec::with_capacity(matched.len());
        for (name, id) in matched {
            self.by_name.remove(&name);
            self.by_id.remove(&id);
            removed.push(id);
        }
        removed
    }

    /// Removes every operation assigned on or before `max_id`, leaving newer
    /// operations registered by a replacement document intact.
    fn remove_up_to(&mut self, max_id: OpId) -> Vec<OpId> {
        let matched: Vec<(String, OpId)> = self
            .by_id
            .iter()
            .filter(|(id, _)| **id <= max_id)
            .map(|(id, name)| (name.clone(), *id))
            .collect();
        let mut removed = Vec::with_capacity(matched.len());
        for (name, id) in matched {
            self.by_name.remove(&name);
            self.by_id.remove(&id);
            removed.push(id);
        }
        removed
    }

    fn names(&self, ids: impl IntoIterator<Item = OpId>) -> Vec<String> {
        ids.into_iter()
            .filter_map(|id| self.by_id.get(&id).cloned())
            .collect()
    }

    fn all_names(&self) -> Vec<String> {
        self.by_id.values().cloned().collect()
    }

    /// Drops active operation bindings after a physical storage replacement
    /// while preserving `retired_clients`, the monotonic `next` counter, and
    /// the shared `watermark` atomic so late IPC from dead documents stays
    /// rejected and pre-reset legacy watermarks cannot tear down post-reset ops.
    pub(super) fn reset_for_recovery(&mut self) {
        self.by_name.clear();
        self.by_id.clear();
    }
}

type Variables = serde_json::Map<String, serde_json::Value>;

/// Optional active-query registration installed by a network write.
pub struct WriteRegistration {
    /// Host operation id.
    pub op_id: String,
    /// Synthetic read relations used by the query.
    pub entity_resolvers: Vec<EntityResolver>,
}

/// Owned inputs for a network response write.
pub struct WriteRequest {
    /// Origin operation excluded from immediate invalidation.
    pub origin_op_id: Option<String>,
    /// Active query registration to install.
    pub registration: Option<WriteRegistration>,
    /// GraphQL document.
    pub query: String,
    /// Selected operation name.
    pub operation_name: Option<String>,
    /// Operation variables.
    pub variables: Variables,
    /// GraphQL response data.
    pub data: serde_json::Value,
    /// Opaque identity witness.
    pub identity: Option<String>,
}

struct EngineParts<'a> {
    engine: &'a mut Engine<TursoStorage>,
    ops: &'a mut OpInterner,
    selections: &'a mut RecordSelectionCache,
    commits: &'a mut commits::CommitLog,
    mail_generation: &'a str,
}

struct EngineState {
    engine: Option<Engine<TursoStorage>>,
    ops: OpInterner,
    selections: RecordSelectionCache,
    commits: commits::CommitLog,
    // Changed whenever the native engine is opened or physically replaced.
    // Revisions alone may repeat across restarts or physical resets.
    mail_generation: String,
    hot_capacity: Option<u32>,
    epoch: u64,
    reset_base_revision: CacheRevision,
    reset_attempted_epoch: Option<u64>,
    consecutive_resets: u32,
    failed_reset_error: Option<String>,
    commits_shared: Arc<commits::Commits>,
    recovery: Option<PhysicalResetRecovery>,
}

impl EngineState {
    fn unavailable_error(&self) -> String {
        self.failed_reset_error.clone().unwrap_or_else(|| {
            "graphql cache storage unavailable after physical reset failure".to_string()
        })
    }

    fn claim_generation_base(&self) -> u64 {
        self.epoch
            .saturating_sub(1)
            .saturating_mul(CLAIM_GENERATION_EPOCH_STRIDE)
    }

    fn decode_claim_generation(
        &self,
        transaction: u64,
        wire_generation: u64,
    ) -> Result<u64, String> {
        wire_generation
            .checked_sub(self.claim_generation_base())
            .filter(|&generation| generation > 0 && generation < CLAIM_GENERATION_EPOCH_STRIDE)
            .ok_or_else(|| format!("stale claim for optimistic transaction {transaction}"))
    }

    fn engine(&self) -> Result<&Engine<TursoStorage>, String> {
        self.engine.as_ref().ok_or_else(|| self.unavailable_error())
    }

    fn engine_mut(&mut self) -> Result<&mut Engine<TursoStorage>, String> {
        if self.engine.is_none() {
            return Err(self.unavailable_error());
        }
        Ok(self.engine.as_mut().expect("checked above"))
    }

    fn parts_mut(&mut self) -> Result<EngineParts<'_>, String> {
        if self.engine.is_none() {
            return Err(self.unavailable_error());
        }
        Ok(EngineParts {
            engine: self.engine.as_mut().expect("checked above"),
            ops: &mut self.ops,
            selections: &mut self.selections,
            commits: &mut self.commits,
            mail_generation: &self.mail_generation,
        })
    }
}

/// Cheaply-clonable handle to the shared engine. Foreground methods serialize
/// through the async mutex. Hydration yields and refetches when superseded.
/// Errors are stringified for the IPC boundary
/// (the JS host rejects the pending call, and the exchange degrades to the
/// network).
#[derive(Clone)]
pub struct EngineHandle {
    inner: Arc<EngineAccess<EngineState>>,
    authority_listener: Option<(String, Arc<authority::AuthorityListener>)>,
    // Per-command capture, never shared mutable state between windows.
    generation: Option<Uuid>,
    // Reads now running with a request id, shared by cloned handles.
    abandons: Arc<abandon::Abandons>,
    // Per-command: this read's registration, when it came with a request id.
    abandon: Option<Arc<abandon::Registration>>,
    // Commits that background writes check against, shared by cloned handles.
    commits: Arc<commits::Commits>,
    // High-water mark of assigned `OpId`s for race-free legacy webview teardown.
    op_watermark: Arc<std::sync::atomic::AtomicU64>,
}

#[cfg(test)]
mod test_hooks {
    thread_local! {
        /// Off, hydrates run whole, for tests to compare with.
        pub(super) static STAGING: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
        pub(super) static STAGED_COMMITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        /// Set, the next staging read fails once.
        pub(super) static FAIL_STAGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        pub(super) static YIELDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        /// Step boundaries at which a background write or a hydrate pauses
        /// once, so a test can queue a command while it holds the engine.
        pub(super) static PAUSE_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        /// The last background write's (stepped aside, restarts).
        pub(super) static LAST_STEPS: std::cell::Cell<(u32, u32)> = const { std::cell::Cell::new((0, 0)) };
    }
}

/// Whether hydrates compute their write before taking the engine back to
/// write it. Tests switch it off to compare with whole hydrates.
fn staging() -> bool {
    #[cfg(test)]
    return test_hooks::STAGING.with(std::cell::Cell::get);
    #[cfg(not(test))]
    true
}

/// Times a background write restarts its steps before it runs whole.
const RESTARTS: u32 = 3;

/// A background write's steps, for its span.
#[derive(Default)]
struct Steps {
    count: u32,
    stepped_aside: u32,
    restarts: u32,
    longest: std::time::Duration,
    began: Option<std::time::Instant>,
}

impl Steps {
    fn began(&mut self) {
        self.began = Some(std::time::Instant::now());
    }

    fn ended(&mut self) {
        if let Some(began) = self.began.take() {
            self.count += 1;
            self.longest = self.longest.max(began.elapsed());
        }
    }

    fn record(&self, superseded: bool) {
        let span = tracing::Span::current();
        span.record("graphql_cache.write.superseded", superseded);
        span.record("graphql_cache.write.steps", self.count);
        span.record("graphql_cache.write.stepped_aside", self.stepped_aside);
        span.record("graphql_cache.write.restarts", self.restarts);
        span.record(
            "graphql_cache.write.longest_step_ms",
            self.longest.as_secs_f64() * 1_000.0,
        );
        #[cfg(test)]
        test_hooks::LAST_STEPS.with(|last| last.set((self.stepped_aside, self.restarts)));
    }
}

/// What a foreground write stored, for the background writes it goes ahead of
/// ([`commits`]): each record it changed as storage now holds it, which
/// includes fields its response did not hold, and each other record of its
/// `response` as the response holds it. `None`, which counts as every record,
/// when storage cannot be read.
async fn stored_by(
    engine: &Engine<TursoStorage>,
    changed: &BTreeSet<EntityKey<'static>>,
    mut response: RecordUpdates,
) -> Option<commits::Stored> {
    let keys: Vec<_> = changed.iter().cloned().collect();
    let records = engine.storage().get_batch(&keys).await.ok()?;
    response.retain(|key, _| !changed.contains(key));
    let mut stored: commits::Stored = response
        .into_iter()
        .map(|(key, record)| (key, Some(record)))
        .collect();
    stored.extend(keys.into_iter().zip(records));
    Some(stored)
}

fn wire_write_result(ops: &OpInterner, result: WriteResult) -> WriteResultWire {
    WriteResultWire {
        unchanged_views: None,
        field_changes: result.field_changes,
        identity_errors: result.identity_errors,
        unwritable_response: result.unwritable_response,
        revision: result.revision.to_string(),
        revision_advanced: result.revision_advanced,
        search_changed_buckets: result.search_changed_buckets,
        changed: result
            .changed
            .into_iter()
            .map(|key| key.0.into_owned())
            .collect(),
        affected_ops: ops.names(result.affected_ops),
        reset: result.reset,
        revalidations: result.revalidations,
        mutation_uuid: result.mutation_uuid,
        engine: None,
    }
}

/// Default hot-tier record cap when the frontend omits `hot_capacity`.
///
/// Desktop retains `cache_core::engine::DEFAULT_HOT_CAPACITY` (10,000 records).
/// Mobile matches `BROWSER_HOT_CAPACITY` (2,500 records) so decoded hot records
/// stay bounded under iOS Jetsam limits while misses read from Turso.
#[cfg(any(target_os = "ios", target_os = "android"))]
const DEFAULT_NATIVE_HOT_CAPACITY: usize = 2_500;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
const DEFAULT_NATIVE_HOT_CAPACITY: usize = cache_core::engine::DEFAULT_HOT_CAPACITY;

/// How long shutdown waits for an idle checkpoint that is copying.
const SHUTDOWN_IDLE_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

fn parse_u64(value: &str, label: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("invalid {label} `{value}`"))
}

fn parse_transaction_id(id: &str) -> Result<u64, String> {
    parse_u64(id, "optimistic transaction id")
}

impl EngineHandle {
    /// Wraps an opened storage backend. A `hot_capacity` of 0 is treated as
    /// unset (engine default).
    pub fn new(storage: TursoStorage, hot_capacity: Option<u32>) -> Self {
        Self::with_schema(storage, hot_capacity, cache_core::meta::bundled_schema())
    }

    /// Constructs the native engine with metadata loaded from its frontend bundle.
    pub fn with_schema(
        storage: TursoStorage,
        hot_capacity: Option<u32>,
        schema: Arc<cache_core::meta::Schema>,
    ) -> Self {
        Self::with_schema_and_recovery(storage, hot_capacity, schema, None)
    }

    /// Constructs the native engine with metadata loaded from its frontend
    /// bundle and an optional physical-reset recovery hook for latched storage
    /// faults.
    pub fn with_schema_and_recovery(
        storage: TursoStorage,
        hot_capacity: Option<u32>,
        schema: Arc<cache_core::meta::Schema>,
        recovery: Option<PhysicalResetRecovery>,
    ) -> Self {
        let engine = Engine::with_schema(
            storage,
            hot_capacity
                .filter(|c| *c > 0)
                .map_or(DEFAULT_NATIVE_HOT_CAPACITY, |c| c as usize),
            schema,
        )
        .with_optimistic_replay(soup_filter_cache_adapter::task_dependency::replay);
        let op_watermark = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let commits: Arc<commits::Commits> = Arc::default();
        let inner = Arc::new(EngineAccess::with_on_release(
            EngineState {
                engine: Some(engine),
                ops: OpInterner::with_watermark(Arc::clone(&op_watermark)),
                selections: RecordSelectionCache::default(),
                commits: commits::CommitLog::default(),
                mail_generation: soup_filter_cache_adapter::mail::new_generation(),
                hot_capacity,
                epoch: 1,
                reset_base_revision: CacheRevision::ZERO,
                reset_attempted_epoch: None,
                consecutive_resets: 0,
                failed_reset_error: None,
                commits_shared: Arc::clone(&commits),
                recovery,
            },
            EngineState::recover_if_latched,
        ));
        idle::install(&inner);
        EngineHandle {
            generation: None,
            authority_listener: None,
            abandons: Arc::default(),
            abandon: None,
            commits,
            op_watermark,
            inner,
        }
    }

    #[cfg(test)]
    pub(super) async fn mail_generation(&self) -> String {
        self.inner.lock().await.mail_generation.clone()
    }

    /// Consumes the sole handle and explicitly closes native Turso storage.
    /// An idle checkpoint holding the engine is waited for, up to
    /// [`SHUTDOWN_IDLE_WAIT`]; none starts after this.
    pub fn shutdown(self) -> Result<(), String> {
        let deadline = std::time::Instant::now() + SHUTDOWN_IDLE_WAIT;
        let Ok(access) = access::unwrap_after_idle(self.inner, deadline) else {
            return Err("graphql cache still has active command handles".to_string());
        };
        let state = access.into_inner();
        let Some(engine) = state.engine else {
            return Ok(());
        };
        let outcome = engine
            .into_storage()
            .try_close()
            .map_err(|error| error.to_string())?;
        match outcome {
            TursoStorageCloseOutcome::Healthy | TursoStorageCloseOutcome::ResetRequired(_) => {
                Ok(())
            }
        }
    }

    /// Returns the current in-memory cache revision.
    pub async fn current_revision(&self) -> Result<CacheRevision, String> {
        Ok(self.inner.lock().await.engine()?.current_revision())
    }

    /// Returns the durable cache generation, initializing it when absent.
    pub async fn current_storage_generation(&self) -> Result<String, String> {
        self.inner
            .lock()
            .await
            .engine_mut()?
            .current_storage_generation()
            .await
            .map(|generation| generation.to_string())
            .map_err(|error| error.to_string())
    }

    /// Merges `schema`, a webview's build, into the engine's and records the
    /// result in storage before native operations use it. A build that
    /// changes the shape of a type the engine knows is refused, and nothing
    /// changes.
    pub async fn install_schema(&self, schema: &cache_core::meta::Schema) -> Result<(), String> {
        let mut state = self.inner.lock().await;
        let engine = state.engine_mut()?;
        let merged = engine.schema().merge(schema).map_err(|e| e.to_string())?;
        engine
            .storage()
            .record_schema(&merged, schema)
            .map_err(|e| e.to_string())?;
        engine.install_schema(&merged).map_err(|e| e.to_string())
    }

    /// Cache read; registers `op_id` as active when given.
    #[tracing::instrument(name = "graphql_cache.native.read", skip_all, err)]
    pub async fn read(
        &self,
        op_id: Option<String>,
        query: String,
        operation_name: Option<String>,
        variables: Variables,
        entity_resolvers: Vec<EntityResolver>,
    ) -> Result<ReadResultWire, String> {
        let mut state = self.ready_op_read(op_id.as_deref()).await?;
        let EngineParts { engine, ops, .. } = state.parts_mut()?;
        let op = op_id.and_then(|name| ops.intern_active(&name));
        engine
            .read_query_with_entity_resolvers(
                op,
                &query,
                operation_name.as_deref(),
                &variables,
                &entity_resolvers,
            )
            .await
            .map(|result| match result {
                ReadResult::Hit { data } => ReadResultWire::Hit { data },
                ReadResult::Miss => ReadResultWire::Miss,
            })
            .map_err(|e| e.to_string())
    }

    /// Incrementally project a query; operation teardown releases its bindings.
    #[tracing::instrument(name = "graphql_cache.native.watch", skip_all, err)]
    pub async fn watch(
        &self,
        op_id: String,
        query: String,
        operation_name: Option<String>,
        variables: Variables,
        entity_resolvers: Vec<EntityResolver>,
        since: Option<String>,
    ) -> Result<cache_core::engine::watch_query::QueryUpdate, String> {
        let since = since
            .map(|value| value.parse::<CacheRevision>())
            .transpose()
            .map_err(|error| error.to_string())?;
        let mut state = self.ready_op_read(Some(&op_id)).await?;
        let EngineParts { engine, ops, .. } = state.parts_mut()?;
        let Some(op) = ops.intern_active(&op_id) else {
            return Ok(cache_core::engine::watch_query::QueryUpdate::Miss {
                revision: engine.current_revision().to_string(),
            });
        };
        engine
            .watch_query(
                op,
                &query,
                operation_name.as_deref(),
                &variables,
                &entity_resolvers,
                since,
            )
            .await
            .map_err(|error| error.to_string())
    }

    /// Projects explicit normalized entity keys without scanning storage.
    pub async fn read_records_by_keys(
        &self,
        document: String,
        fragment_name: String,
        keys: Vec<String>,
    ) -> Result<RecordSelectionResultWire, String> {
        let mut state = self.ready_read().await?;
        let EngineParts {
            engine, selections, ..
        } = state.parts_mut()?;
        let schema = engine.schema_snapshot();
        let selection = selections
            .get(&schema, document, fragment_name)
            .map_err(|error| error.to_string())?;
        let keys: Vec<_> = keys.into_iter().map(|key| EntityKey(key.into())).collect();
        engine
            .read_records_by_keys(&selection, &keys)
            .await
            .map(|result| RecordSelectionResultWire {
                revision: result.revision.to_string(),
                records: result.value,
            })
            .map_err(|error| error.to_string())
    }

    /// Searches the compact materialized projection without record scans.
    pub async fn search(&self, request: SearchRequest) -> Result<SearchPage, String> {
        self.ready_read()
            .await?
            .engine_mut()?
            .search(&request)
            .await
            .map_err(|error| error.to_string())
    }

    /// Evaluates a Soup predicate or a cached Mail page.
    pub async fn entity_filter(
        &self,
        request: EntityFilterRequest,
    ) -> Result<EntityFilterResult, String> {
        let mut state = self.ready_read().await?;
        let EngineParts {
            engine,
            selections,
            mail_generation,
            ..
        } = state.parts_mut()?;
        soup::filter(engine, selections, mail_generation, request).await
    }

    /// Reads a retained live view, atomically checking its specification identity.
    pub async fn resume_entity_filter(
        &self,
        id: String,
        registration_id: cache_core::engine::live_query::LiveQueryRegistration,
        since: Option<String>,
    ) -> Result<Option<soup::LiveQueryResult>, String> {
        let since = since
            .map(|revision| revision.parse())
            .transpose()
            .map_err(|error: cache_core::revision::ParseCacheRevisionError| error.to_string())?;
        self.ready_read()
            .await?
            .engine_mut()?
            .resume_live_query(&id, registration_id, since)
            .await
            .map(|update| update.map(|update| soup::LiveQueryResult::LiveQuery { update }))
            .map_err(|error| error.to_string())
    }

    /// Recovers cached query variables without materializing each variant.
    pub async fn inspect_query_variants(
        &self,
        query: String,
        operation_name: Option<String>,
        path: Vec<String>,
    ) -> Result<Vec<CachedQueryVariant>, String> {
        self.ready_read()
            .await?
            .engine_mut()?
            .inspect_query_variants(&QueryInspection {
                query,
                operation_name,
                path,
                variable_filters: Vec::new(),
            })
            .await
            .map_err(|error| error.to_string())
    }

    /// Enumerates and materializes cached variants of one generated query field.
    pub async fn inspect_query(
        &self,
        query: String,
        operation_name: Option<String>,
        path: Vec<String>,
        variable_filters: Vec<serde_json::Map<String, serde_json::Value>>,
    ) -> Result<Vec<CachedQueryInstance>, String> {
        self.ready_read()
            .await?
            .engine_mut()?
            .inspect_query(&QueryInspection {
                query,
                operation_name,
                path,
                variable_filters,
            })
            .await
            .map_err(|error| error.to_string())
    }

    /// Normalizes and stores a network response.
    #[tracing::instrument(
        name = "graphql_cache.native.write",
        skip_all,
        fields(
            graphql_cache.write.background = false,
            graphql_cache.write.proof_ms = tracing::field::Empty,
            graphql_cache.write.unchanged_views = tracing::field::Empty,
            graphql_cache.write.proof_failed = tracing::field::Empty,
        ),
        err
    )]
    pub async fn write(&self, request: WriteRequest) -> Result<WriteResultWire, String> {
        let WriteRequest {
            origin_op_id,
            registration,
            query,
            operation_name,
            variables,
            data,
            identity,
        } = request;
        let mut state = self.snapshot_write().await?;
        let EngineParts {
            engine,
            ops,
            commits,
            ..
        } = state.parts_mut()?;
        let origin = origin_op_id.and_then(|name| ops.intern_active(&name));
        let registration = registration.and_then(|registration| {
            let op_id = ops.intern_active(&registration.op_id)?;
            Some((op_id, registration.entity_resolvers))
        });
        let input = NetworkWrite {
            query: &query,
            operation_name: operation_name.as_deref(),
            variables: &variables,
            data: &data,
            identity: identity.as_deref(),
        };
        let registration =
            registration
                .as_ref()
                .map(|(op_id, entity_resolvers)| QueryRegistration {
                    op_id: *op_id,
                    entity_resolvers,
                });
        // One normalization serves the projection passes and the write. A
        // response that fails it takes the path that normalizes twice, which
        // reports its error where it always has.
        let normalized = engine.normalize_network(registration, input).ok();
        // Kept before the write takes the normalization, for the background
        // writes this one goes ahead of. `None` counts as every record.
        let response = self.commits.watched().then(|| {
            normalized
                .as_ref()
                .map(|normalized| normalized.updates().clone())
        });
        let projections = soup::write_projections(
            engine,
            &query,
            operation_name.as_deref(),
            &variables,
            &data,
            identity.as_deref(),
            normalized.as_ref().map(NormalizedResponse::updates),
        )
        .await?;
        let result = match normalized {
            Some(normalized) => {
                engine
                    .write_normalized_query(origin, input, normalized, projections)
                    .await
            }
            None => {
                engine
                    .write_query_with_registration_and_projections(
                        origin,
                        registration,
                        input,
                        projections,
                    )
                    .await
            }
        }
        .map_err(|e| e.to_string())?;
        let stored = match response.flatten() {
            Some(response) => stored_by(engine, &result.changed, response).await,
            None => None,
        };
        self.commits.settle(commits, || stored);
        self.publish_bound_generation(engine);
        let mut wire = wire_write_result(ops, result);
        // The live views this write left as they were, which a hydrate
        // already reports, so their readers skip a read. Optional: a failed
        // proof leaves every view to read again.
        if wire.revision_advanced && !wire.reset {
            let started = std::time::Instant::now();
            let proof = engine.unchanged_observed_windows().await;
            let span = tracing::Span::current();
            span.record(
                "graphql_cache.write.proof_ms",
                started.elapsed().as_secs_f64() * 1_000.0,
            );
            match proof {
                Ok(views) => {
                    span.record("graphql_cache.write.unchanged_views", views.len());
                    wire.unchanged_views = Some(views);
                }
                Err(error) => {
                    span.record("graphql_cache.write.proof_failed", true);
                    tracing::warn!(%error, "write proof failed; every live view reads again");
                }
            }
        }
        Ok(wire)
    }

    /// Stores a query response nobody waits for, as a background command: in
    /// steps, between which commands waiting for their turn run (see
    /// `access`). A step that finds storage or the schema changed starts the
    /// write again, and after [`RESTARTS`] it runs whole. It is refused with
    /// [`commits::SUPERSEDED`] when a foreground write since it arrived
    /// changed one of its records: it may predate that write. An operation
    /// torn down since it arrived gets no registration back.
    #[tracing::instrument(
        name = "graphql_cache.native.write",
        skip_all,
        fields(
            graphql_cache.write.background = true,
            graphql_cache.write.superseded = tracing::field::Empty,
            graphql_cache.write.steps = tracing::field::Empty,
            graphql_cache.write.stepped_aside = tracing::field::Empty,
            graphql_cache.write.restarts = tracing::field::Empty,
            graphql_cache.write.longest_step_ms = tracing::field::Empty,
        ),
        err
    )]
    pub async fn write_in_background(
        &self,
        request: WriteRequest,
    ) -> Result<WriteResultWire, String> {
        let arrival = self.commits.arrive();
        let WriteRequest {
            origin_op_id,
            registration,
            query,
            operation_name,
            variables,
            data,
            identity,
        } = request;
        let input = NetworkWrite {
            query: &query,
            operation_name: operation_name.as_deref(),
            variables: &variables,
            data: &data,
            identity: identity.as_deref(),
        };
        let mut steps = Steps::default();
        let mut state = self.snapshot_background_write().await?;
        steps.began();
        let (normalized, projections, registered) = 'compute: loop {
            // Computed from storage as it stands; a command that stepped in
            // and changed it starts the write again.
            let storage_epoch = state.epoch;
            let wal = state.engine()?.storage().wal_position().ok();
            let schema = state.engine()?.schema_snapshot();
            let stepping = steps.restarts < RESTARTS && wal.is_some();
            let unmoved = |state: &EngineState| {
                state.epoch == storage_epoch
                    && state.engine.as_ref().is_some_and(|engine| {
                        engine.storage().wal_position().ok() == wal
                            && Arc::ptr_eq(&engine.schema_snapshot(), &schema)
                    })
            };
            let registered = registration
                .as_ref()
                .filter(|registration| !arrival.torn_down(&state.commits, &registration.op_id))
                .and_then(|registration| {
                    let op_id = state.ops.intern_active(&registration.op_id)?;
                    Some((op_id, &registration.entity_resolvers))
                });
            let normalized = state
                .engine_mut()?
                .normalize_network(
                    registered.map(|(op_id, entity_resolvers)| QueryRegistration {
                        op_id,
                        entity_resolvers,
                    }),
                    input,
                )
                .ok();
            let mut passes = soup::write_passes(
                state.engine_mut()?,
                &query,
                operation_name.as_deref(),
                &data,
                identity.as_deref(),
            )
            .await?;
            let response = soup::write_response(
                &schema,
                &query,
                operation_name.as_deref(),
                &variables,
                &data,
                normalized.as_ref().map(NormalizedResponse::updates),
            );
            loop {
                if stepping {
                    state = self.let_commands_run(state, &mut steps).await;
                    if !unmoved(&state) {
                        drop(response);
                        self.recheck_hydration(&mut state).await?;
                        steps.restarts += 1;
                        continue 'compute;
                    }
                }
                if let WritePassStep::Done(projections) = passes
                    .step(state.engine_mut()?, &response)
                    .await
                    .map_err(|error| error.to_string())?
                {
                    drop(response);
                    if stepping {
                        state = self.let_commands_run(state, &mut steps).await;
                        if !unmoved(&state) {
                            self.recheck_hydration(&mut state).await?;
                            steps.restarts += 1;
                            continue 'compute;
                        }
                    }
                    break 'compute (normalized, projections, registered);
                }
            }
        };
        let EngineParts {
            engine,
            ops,
            commits,
            ..
        } = state.parts_mut()?;
        if arrival.overtaken(
            commits,
            normalized.as_ref().map(NormalizedResponse::updates),
        ) {
            steps.ended();
            steps.record(true);
            return Err(commits::SUPERSEDED.to_owned());
        }
        // A teardown that ran between its steps: write without registering
        // the operation again.
        let (normalized, registered) = match registered {
            Some((op_id, _))
                if registration.as_ref().is_some_and(|registration| {
                    arrival.torn_down(commits, &registration.op_id)
                        || ops.is_retired(&registration.op_id)
                        || !ops.has_active(&registration.op_id, op_id)
                }) =>
            {
                (engine.normalize_network(None, input).ok(), None)
            }
            registered => (normalized, registered),
        };
        let origin = origin_op_id
            .filter(|name| !arrival.torn_down(commits, name))
            .and_then(|name| ops.intern_active(&name));
        let result = match normalized {
            Some(normalized) => {
                engine
                    .write_normalized_query(origin, input, normalized, projections)
                    .await
            }
            None => {
                engine
                    .write_query_with_registration_and_projections(
                        origin,
                        registered.map(|(op_id, entity_resolvers)| QueryRegistration {
                            op_id,
                            entity_resolvers,
                        }),
                        input,
                        projections,
                    )
                    .await
            }
        }
        .map_err(|e| e.to_string())?;
        self.publish_bound_generation(engine);
        steps.ended();
        steps.record(false);
        Ok(wire_write_result(ops, result))
    }

    /// Ends a background command's step: it gives its turn to commands
    /// waiting for one, or the engine to reads waiting for it, and takes
    /// them back after.
    async fn let_commands_run<'a>(
        &'a self,
        state: AccessGuard<'a, EngineState>,
        steps: &mut Steps,
    ) -> AccessGuard<'a, EngineState> {
        steps.ended();
        #[cfg(test)]
        if test_hooks::PAUSE_STEPS.with(|pauses| pauses.replace(pauses.get().saturating_sub(1))) > 0
        {
            tokio::task::yield_now().await;
        }
        let state = if self.inner.commands_waiting() {
            match state.step_aside(&self.inner) {
                Ok(aside) => {
                    steps.stepped_aside += 1;
                    aside.resume().await
                }
                Err(state) => self.let_reads_run(state).await,
            }
        } else {
            self.let_reads_run(state).await
        };
        steps.began();
        state
    }

    /// Stores a query response and returns only fields not marked
    /// `@cacheOnly`.
    #[tracing::instrument(name = "graphql_cache.native.hydrate_query", skip_all, err)]
    pub async fn hydrate_query(
        &self,
        query: String,
        operation_name: Option<String>,
        variables: Variables,
        data: serde_json::Value,
        identity: Option<String>,
        hydration_scope: Option<HydrationScope>,
    ) -> Result<HydrationWriteResultWire, String> {
        let write = NetworkWrite {
            query: &query,
            operation_name: operation_name.as_deref(),
            variables: &variables,
            data: &data,
            identity: identity.as_deref(),
        };
        let epoch = self.inner.write_epoch();
        let mut state = self.snapshot_hydration(epoch, false).await?;
        // One normalization serves the projection passes and the write, as in
        // `write`.
        let storage_epoch = state.epoch;
        let mut normalized = state.engine_mut()?.normalize_network(None, write).ok();
        let normalized_under = state.engine()?.schema_snapshot();
        // Compute the write in read-only steps (the authoritative rows, each
        // projection pass, the merge), letting commands or reads that queued
        // meanwhile run after each (`give_way`). If storage or the schema
        // moved anyway, the hydrate runs whole after rechecking the session.
        let mut reuse = None;
        if staging()
            && let Ok(wal) = state.engine()?.storage().wal_position()
        {
            let unmoved = |state: &EngineState| {
                state.epoch == storage_epoch
                    && state.engine.as_ref().is_some_and(|engine| {
                        engine.storage().wal_position().ok() == Some(wal)
                            && Arc::ptr_eq(&engine.schema_snapshot(), &normalized_under)
                    })
            };
            // A failed read is the hydrate's error, as it is for a whole
            // one: retrying it whole could succeed where that failed.
            let mut passes = soup::write_passes(
                state.engine_mut()?,
                &query,
                operation_name.as_deref(),
                &data,
                identity.as_deref(),
            )
            .await?;
            let schema = state.engine()?.schema_snapshot();
            let response = soup::write_response(
                &schema,
                &query,
                operation_name.as_deref(),
                &variables,
                &data,
                normalized.as_ref().map(NormalizedResponse::updates),
            );
            let mut projections = None;
            loop {
                state = self.give_way(state, epoch).await?;
                if !unmoved(&state) {
                    break;
                }
                if let WritePassStep::Done(done) = passes
                    .step(state.engine_mut()?, &response)
                    .await
                    .map_err(|error| error.to_string())?
                {
                    projections = Some(done);
                    state = self.give_way(state, epoch).await?;
                    break;
                }
            }
            drop(response);
            if let Some(projections) = projections
                && unmoved(&state)
            {
                let staged = state
                    .engine_mut()?
                    .stage_normalized_hydrate(
                        write,
                        &mut normalized,
                        hydration_scope.as_ref(),
                        &projections,
                    )
                    .await
                    .map_err(|error| error.to_string());
                #[cfg(test)]
                let staged = match test_hooks::FAIL_STAGE.with(|fail| fail.replace(false)) {
                    true => Err("injected staging failure".to_string()),
                    false => staged,
                };
                let staged = staged?;
                match staged {
                    Some(staged) => {
                        state = self.give_way(state, epoch).await?;
                        if unmoved(&state) {
                            let EngineParts { engine, ops, .. } = state.parts_mut()?;
                            if engine.staged_hydrate_current(&staged) {
                                let result = engine
                                    .commit_staged_hydrate(staged, projections)
                                    .await
                                    .map_err(|error| error.to_string())?;
                                #[cfg(test)]
                                test_hooks::STAGED_COMMITS
                                    .with(|commits| commits.set(commits.get() + 1));
                                return Ok(self.hydration_wire(engine, ops, result).await);
                            }
                        }
                    }
                    // Not staged (it binds the account, meets optimistic
                    // layers, or fails admission): the projections still hold.
                    None => reuse = Some(projections),
                }
            }
            self.recheck_hydration(&mut state).await?;
            // A command that took the engine while this hydrate gave way may
            // have installed a schema, which its write must run under.
            if !Arc::ptr_eq(&state.engine()?.schema_snapshot(), &normalized_under) {
                normalized = state.engine_mut()?.normalize_network(None, write).ok();
                reuse = None;
            }
        }
        let EngineParts { engine, ops, .. } = state.parts_mut()?;
        let projections = match reuse {
            Some(projections) => projections,
            None => {
                soup::write_projections(
                    engine,
                    &query,
                    operation_name.as_deref(),
                    &variables,
                    &data,
                    identity.as_deref(),
                    normalized.as_ref().map(NormalizedResponse::updates),
                )
                .await?
            }
        };
        let result = match (hydration_scope, normalized) {
            (Some(scope), Some(normalized)) => {
                engine
                    .hydrate_normalized_query_in_scope(write, normalized, &scope, projections)
                    .await
            }
            (Some(scope), None) => {
                engine
                    .hydrate_query_in_scope(write, &scope, projections)
                    .await
            }
            (None, Some(normalized)) => {
                engine
                    .hydrate_normalized_query(write, normalized, projections)
                    .await
            }
            (None, None) => {
                engine
                    .hydrate_query_with_projections(
                        &query,
                        operation_name.as_deref(),
                        &variables,
                        &data,
                        identity.as_deref(),
                        projections,
                    )
                    .await
            }
        }
        .map_err(|error| error.to_string())?;
        Ok(self.hydration_wire(engine, ops, result).await)
    }

    /// Ends a hydrate's step. Commands waiting for a turn take the engine
    /// first, and the hydrate fails if one of them wrote: it may hold older
    /// data. Otherwise reads waiting for the engine run first.
    async fn give_way<'a>(
        &'a self,
        state: AccessGuard<'a, EngineState>,
        epoch: u64,
    ) -> Result<AccessGuard<'a, EngineState>, String> {
        #[cfg(test)]
        if test_hooks::PAUSE_STEPS.with(|pauses| pauses.replace(pauses.get().saturating_sub(1))) > 0
        {
            tokio::task::yield_now().await;
        }
        if !self.inner.commands_waiting() {
            return Ok(self.let_reads_run(state).await);
        }
        drop(state);
        self.snapshot_hydration(epoch, true).await
    }

    /// Gives the engine to reads that queued for it, keeping this hydrate's
    /// turn, and takes it back after them.
    async fn let_reads_run<'a>(
        &'a self,
        state: AccessGuard<'a, EngineState>,
    ) -> AccessGuard<'a, EngineState> {
        #[cfg(test)]
        test_hooks::YIELDS.with(|yields| yields.set(yields.get() + 1));
        match state.yield_to_reads(&self.inner) {
            Ok(turn) => turn.resume().await,
            Err(state) => state,
        }
    }

    async fn hydration_wire(
        &self,
        engine: &mut Engine<TursoStorage>,
        ops: &OpInterner,
        result: HydrationWriteResult,
    ) -> HydrationWriteResultWire {
        // Invalidation evidence is optional: a failed proof must not reject a committed hydration.
        let unchanged_views = engine
            .unchanged_observed_windows()
            .await
            .unwrap_or_default();
        self.publish_bound_generation(engine);
        HydrationWriteResultWire {
            unchanged_views,
            search_changed_buckets: result.search_changed_buckets,
            write_result: wire_write_result(ops, result.write_result),
            data: result.data,
        }
    }

    /// Durably queues a mutation and its optimistic layer, then attempts to
    /// claim the strict queue head while retaining the same engine lock.
    #[allow(clippy::too_many_arguments)]
    pub async fn enqueue_optimistic_mutation(
        &self,
        origin_op_id: Option<String>,
        uuid: String,
        query: String,
        operation_name: Option<String>,
        variables: Variables,
        data: serde_json::Value,
        link_patches: Vec<OptimisticLinkPatch>,
        revalidations: Vec<QueryRevalidation>,
        identity_bindings: Vec<cache_core::identity::IdentityBinding>,
        created_at_ms: i64,
        lease_owner: String,
        now_ms: i64,
        lease_expires_at_ms: i64,
        client_metadata: Option<serde_json::Value>,
        uncertain_calendar_event_keys: Vec<String>,
        task_dependency_recipe: Option<cache_core::task_dependency::TaskDependencyRecipe>,
    ) -> Result<EnqueueOptimisticMutationResultWire, String> {
        let mut state = self.inner.write().await;
        self.resume_retirement(&mut state).await?;
        let claim_generation_base = state.claim_generation_base();
        let EngineParts {
            engine,
            ops,
            selections,
            ..
        } = state.parts_mut()?;
        let origin = origin_op_id.and_then(|name| ops.intern_active(&name));
        let client_metadata = soup_filter_cache_adapter::permissions::legacy_draft_metadata(
            client_metadata,
            &data,
            operation_name.as_deref(),
        );
        let admitted = engine
            .snapshot_is_current(self.generation)
            .await
            .map_err(|error| error.to_string())?;
        let projections = if admitted {
            soup::optimistic_projections(
                engine,
                &query,
                operation_name.as_deref(),
                &variables,
                &data,
                created_at_ms,
            )
            .await?
        } else {
            Vec::new()
        };
        let email_trash_restore = if let (true, Some(generation)) = (admitted, self.generation) {
            match soup_filter_cache_adapter::mail::trash_restore::capture(
                engine,
                selections,
                generation,
                &query,
                operation_name.as_deref(),
                &variables,
            )
            .await
            {
                Ok(snapshot) => snapshot,
                Err(error @ cache_core::engine::EngineError::Storage(storage))
                    if storage.requires_physical_reset() =>
                {
                    return Err(error.to_string());
                }
                Err(_) => None,
            }
        } else {
            None
        };
        let input = BeginOptimisticWrite {
            task_dependency_recipe: task_dependency_recipe.as_ref(),
            client_metadata: client_metadata.as_ref(),
            uuid: &uuid,
            query: &query,
            operation_name: operation_name.as_deref(),
            variables: &variables,
            data: &data,
            link_patches: &link_patches,
            revalidations: &revalidations,
            created_at_ms,
            identity_bindings: &identity_bindings,
        };
        let claim = MutationClaimRequest {
            owner: lease_owner,
            now_ms,
            lease_expires_at_ms,
        };
        let uncertain = uncertain_calendar_event_keys
            .into_iter()
            .map(|key| EntityKey(key.into()))
            .collect();
        let result = engine
            .enqueue_optimistic_mutation_in_generation(
                origin,
                input,
                claim,
                cache_core::engine::authority::OptimisticEffects {
                    projections,
                    uncertain_calendar_event_keys: uncertain,
                },
                self.generation,
            )
            .await
            .map_err(|error| error.to_string())?;
        let initial_claim = match result.initial_claim {
            InitialClaimOutcome::Claimed(claimed) => InitialMutationClaimWire::Claimed {
                mutation: ClaimedMutationWire::from_claimed(*claimed, claim_generation_base)?,
            },
            InitialClaimOutcome::NotRunnable => InitialMutationClaimWire::NotRunnable,
            InitialClaimOutcome::Failed(error) => InitialMutationClaimWire::Failed {
                error: error.to_string(),
            },
        };
        let mut write = wire_write_result(ops, result.write_result);
        write.engine = Some(state.timing());
        Ok(EnqueueOptimisticMutationResultWire {
            email_trash_restore: if matches!(
                result.upsert_kind,
                cache_core::queue::MutationUpsertKind::Inserted
            ) {
                email_trash_restore
            } else {
                None
            },
            transaction_id: result.transaction_id.to_string(),
            upsert_kind: result.upsert_kind.into(),
            result: write,
            initial_claim,
        })
    }

    /// Reads queued operations without acquiring their leases.
    pub async fn inspect_mutations(
        &self,
    ) -> Result<Vec<cache_core::queue::MutationInspection>, String> {
        let state = self.inner.lock().await;
        let claim_generation_base = state.claim_generation_base();
        let mut mutations =
            soup_filter_cache_adapter::permissions::inspect_authored_mutations(state.engine()?)
                .await
                .map_err(|error| error.to_string())?;
        if claim_generation_base > 0 {
            for mutation in &mut mutations {
                if let Some(lease) = &mut mutation.lease
                    && let Ok(generation) = lease.generation.parse::<u64>()
                {
                    lease.generation = generation
                        .checked_add(claim_generation_base)
                        .ok_or_else(|| "optimistic mutation lease generation overflow".to_string())?
                        .to_string();
                }
            }
        }
        Ok(mutations)
    }

    /// Claims the strict mutation queue head when it is runnable.
    pub async fn claim_next_mutation(
        &self,
        owner: String,
        now_ms: i64,
        lease_expires_at_ms: i64,
    ) -> Result<Option<ClaimedMutationWire>, String> {
        let mut state = self.inner.lock().await;
        let claim_generation_base = state.claim_generation_base();
        state
            .engine_mut()?
            .claim_next_mutation(MutationClaimRequest {
                owner,
                now_ms,
                lease_expires_at_ms,
            })
            .await
            .map_err(|e| e.to_string())?
            .map(|claimed| ClaimedMutationWire::from_claimed(claimed, claim_generation_base))
            .transpose()
    }

    /// Retains a retryable mutation and releases its claim.
    pub async fn defer_optimistic_write(
        &self,
        transaction_id: String,
        lease_owner: String,
        lease_generation: String,
        next_attempt_at_ms: i64,
        error: String,
        server_failure: bool,
    ) -> Result<DeferOptimisticWriteResultWire, String> {
        let transaction = parse_transaction_id(&transaction_id)?;
        let wire_generation = parse_u64(&lease_generation, "lease generation")?;
        let mut state = self.inner.lock().await;
        let claim = MutationClaimToken {
            owner: lease_owner,
            generation: state.decode_claim_generation(transaction, wire_generation)?,
        };
        let EngineParts { engine, ops, .. } = state.parts_mut()?;
        match engine
            .defer_optimistic_write(
                transaction,
                claim,
                next_attempt_at_ms,
                error,
                server_failure,
            )
            .await
            .map_err(|e| e.to_string())?
        {
            DeferOptimisticWriteResult::Deferred => Ok(DeferOptimisticWriteResultWire::Deferred),
            DeferOptimisticWriteResult::DiscardedSuperseded(result) => {
                Ok(DeferOptimisticWriteResultWire::DiscardedSuperseded {
                    replacement_transaction_id: result.replacement_transaction_id.to_string(),
                    result: wire_write_result(ops, result.write_result),
                })
            }
        }
    }

    /// Replaces a claimed optimistic layer with the real network response.
    pub async fn commit_optimistic_write(
        &self,
        transaction_id: String,
        lease_owner: String,
        lease_generation: String,
        query: String,
        operation_name: Option<String>,
        variables: Variables,
        data: serde_json::Value,
    ) -> Result<CommitOptimisticWriteResultWire, String> {
        let transaction = parse_transaction_id(&transaction_id)?;
        let wire_generation = parse_u64(&lease_generation, "lease generation")?;
        let mut state = self.inner.write().await;
        self.resume_retirement(&mut state).await?;
        let claim = MutationClaimToken {
            owner: lease_owner,
            generation: state.decode_claim_generation(transaction, wire_generation)?,
        };
        let EngineParts {
            engine,
            ops,
            commits,
            ..
        } = state.parts_mut()?;
        let admitted = engine
            .snapshot_is_current(self.generation)
            .await
            .map_err(|error| error.to_string())?;
        let projections = if admitted {
            match soup::write_projections(
                engine,
                &query,
                operation_name.as_deref(),
                &variables,
                &data,
                None,
                None,
            )
            .await
            {
                Ok(projections) => projections,
                // The engine settles a response that does not normalize
                // without its content, so nothing is projected from it.
                Err(error) => {
                    let schema = engine.schema_snapshot();
                    let response = soup::write_response(
                        &schema,
                        &query,
                        operation_name.as_deref(),
                        &variables,
                        &data,
                        None,
                    );
                    if response.normalizes() {
                        return Err(error);
                    }
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };
        let result = engine
            .commit_optimistic_write_in_generation(
                transaction,
                claim,
                NetworkWrite {
                    query: &query,
                    operation_name: operation_name.as_deref(),
                    variables: &variables,
                    data: &data,
                    identity: None,
                },
                projections,
                self.generation,
            )
            .await
            .map_err(|e| e.to_string())?;

        match &result {
            CommitOptimisticWriteResult::Committed(written)
            | CommitOptimisticWriteResult::CommittedSuperseded(
                cache_core::engine::SupersededMutationResult {
                    write_result: written,
                    ..
                },
            ) => {
                // Also the records its response holds where the stored value
                // did not change: an older response must not land on those
                // either.
                let stored = match self.commits.watched().then(|| {
                    engine.normalize_network(
                        None,
                        NetworkWrite {
                            query: &query,
                            operation_name: operation_name.as_deref(),
                            variables: &variables,
                            data: &data,
                            identity: None,
                        },
                    )
                }) {
                    Some(Ok(response)) => {
                        stored_by(engine, &written.changed, response.updates().clone()).await
                    }
                    _ => None,
                };
                self.commits.settle(commits, || stored);
            }
            // A failed commit drops its layer and changes no stored record.
            CommitOptimisticWriteResult::Failed(_) => {}
        }
        let mut wire = match result {
            CommitOptimisticWriteResult::Failed(result) => {
                CommitOptimisticWriteResultWire::Failed {
                    error: result.error,
                    replacement_transaction_id: result
                        .replacement_transaction_id
                        .map(|id| id.to_string()),
                    result: wire_write_result(ops, result.write_result),
                }
            }
            CommitOptimisticWriteResult::Committed(result) => {
                CommitOptimisticWriteResultWire::Committed {
                    result: wire_write_result(ops, result),
                }
            }
            CommitOptimisticWriteResult::CommittedSuperseded(result) => {
                CommitOptimisticWriteResultWire::CommittedSuperseded {
                    replacement_transaction_id: result.replacement_transaction_id.to_string(),
                    result: wire_write_result(ops, result.write_result),
                }
            }
        };
        let (CommitOptimisticWriteResultWire::Failed { result, .. }
        | CommitOptimisticWriteResultWire::Committed { result }
        | CommitOptimisticWriteResultWire::CommittedSuperseded { result, .. }) = &mut wire;
        result.engine = Some(state.timing());
        Ok(wire)
    }

    /// Permanently fails a claimed mutation and drops its optimistic layer.
    pub async fn rollback_optimistic_write(
        &self,
        transaction_id: String,
        lease_owner: String,
        lease_generation: String,
    ) -> Result<RollbackOptimisticWriteResultWire, String> {
        let transaction = parse_transaction_id(&transaction_id)?;
        let wire_generation = parse_u64(&lease_generation, "lease generation")?;
        let mut state = self.inner.write().await;
        let claim = MutationClaimToken {
            owner: lease_owner,
            generation: state.decode_claim_generation(transaction, wire_generation)?,
        };
        let EngineParts { engine, ops, .. } = state.parts_mut()?;
        match engine
            .rollback_optimistic_write_with_outcome(transaction, claim)
            .await
            .map_err(|e| e.to_string())?
        {
            RollbackOptimisticWriteResult::RolledBack(result) => {
                Ok(RollbackOptimisticWriteResultWire::RolledBack {
                    result: wire_write_result(ops, result),
                })
            }
            RollbackOptimisticWriteResult::DiscardedSuperseded(result) => {
                Ok(RollbackOptimisticWriteResultWire::DiscardedSuperseded {
                    replacement_transaction_id: result.replacement_transaction_id.to_string(),
                    result: wire_write_result(ops, result.write_result),
                })
            }
        }
    }

    /// Evicts records by entity key; returns the affected registered op ids.
    pub async fn invalidate(
        &self,
        keys: Vec<String>,
    ) -> Result<AffectedOperationsResultWire, String> {
        let mut state = self.snapshot_write().await?;
        let EngineParts {
            engine,
            ops,
            commits,
            ..
        } = state.parts_mut()?;
        let projections = soup::invalidation_projections(engine, &keys).await?;
        let keys: Vec<EntityKey<'static>> =
            keys.into_iter().map(|key| EntityKey(key.into())).collect();
        let affected = engine
            .invalidate_keys_with_projections(&keys, projections)
            .await
            .map_err(|error| error.to_string())?;
        // Every field of each.
        self.commits.settle(commits, || {
            Some(keys.iter().map(|key| (key.clone(), None)).collect())
        });
        Ok(AffectedOperationsResultWire {
            revision: affected.revision.to_string(),
            affected_ops: ops.names(affected.value),
        })
    }

    /// Deletes stale records from durable and hot storage and returns the
    /// registered operations that traversed them.
    pub async fn delete_records(
        &self,
        keys: Vec<String>,
    ) -> Result<AffectedOperationsResultWire, String> {
        let mut state = self.snapshot_write().await?;
        let EngineParts {
            engine,
            ops,
            commits,
            ..
        } = state.parts_mut()?;
        let projections = soup::deletion_projections(engine, &keys).await?;
        let keys: Vec<EntityKey<'static>> =
            keys.into_iter().map(|key| EntityKey(key.into())).collect();
        let affected = engine
            .delete_keys_with_projection_changes(&keys, projections)
            .await
            .map_err(|e| e.to_string())?;
        // Every field of each.
        self.commits.settle(commits, || {
            Some(keys.iter().map(|key| (key.clone(), None)).collect())
        });
        Ok(AffectedOperationsResultWire {
            revision: affected.revision.to_string(),
            affected_ops: ops.names(affected.value),
        })
    }

    /// Unregisters an operation (urql teardown).
    pub async fn teardown(&self, op_id: String) -> Result<(), String> {
        let mut state = self.inner.lock().await;
        let EngineState {
            engine,
            ops,
            commits,
            ..
        } = &mut *state;
        if let Some(id) = ops.remove(&op_id)
            && let Some(engine) = engine.as_mut()
        {
            engine.teardown_operation(id);
        }
        self.commits.tear_down(commits, &op_id);
        Ok(())
    }

    /// Unregisters every operation belonging to `client_id` (prefix `"{client_id}:"`).
    ///
    /// Called when a webview document unloads or its WebContent process is
    /// terminated so dead documents stop accumulating dependency state and
    /// receiving `ops-affected` broadcasts.
    pub async fn teardown_client(&self, client_id: &str) -> usize {
        let mut state = self.inner.lock().await;
        let EngineState { engine, ops, .. } = &mut *state;
        let ids = ops.remove_client(client_id);
        let count = ids.len();
        if let Some(engine) = engine.as_mut() {
            for id in ids {
                engine.teardown_operation(id);
            }
        }
        count
    }

    /// Returns the highest operation id assigned so far without acquiring the
    /// engine lock.
    pub(crate) fn op_watermark(&self) -> OpId {
        self.op_watermark.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Unregisters every active operation assigned on or before `max_op_id`.
    ///
    /// Used as a single-webview mobile fallback when a terminated WebContent
    /// document belonged to an older OTA bundle that did not send its `clientId`.
    /// Bounding teardown to a watermark snapshotted before reloading prevents
    /// wiping live subscriptions registered by the replacement document.
    pub async fn teardown_ops_through(&self, max_op_id: OpId) -> usize {
        if max_op_id == 0 {
            return 0;
        }
        let mut state = self.inner.lock().await;
        let EngineState { engine, ops, .. } = &mut *state;
        let ids = ops.remove_up_to(max_op_id);
        let count = ids.len();
        if let Some(engine) = engine.as_mut() {
            for id in ids {
                engine.teardown_operation(id);
            }
        }
        count
    }

    /// Evicts re-materializable in-memory caches under OS memory pressure
    /// without altering durable data, active dependencies, or queued mutations.
    pub async fn shrink_memory(&self) {
        let mut state = self.inner.lock().await;
        if let Some(engine) = state.engine.as_mut() {
            engine.shrink_memory();
            engine.storage().shrink_memory();
        }
        state.selections.clear();
    }

    /// Drops all cached state (logout).
    pub async fn clear(&self) -> Result<CacheRevision, String> {
        let mut state = self.inner.write().await;
        let revision = state
            .engine_mut()?
            .clear()
            .await
            .map_err(|e| e.to_string())?;
        self.commits.settle(&mut state.commits, || None);
        Ok(revision)
    }
}

#[cfg(test)]
mod test;
