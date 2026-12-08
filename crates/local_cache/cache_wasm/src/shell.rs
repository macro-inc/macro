use async_lock::Mutex;
use cache_core::codec::{
    CACHE_FORMAT_VERSION, CACHE_SCHEMA_COMPATIBILITY_EPOCH, UNVERSIONED_STORAGE_VERSIONS,
    cache_database_name, legacy_cache_database_name,
};
use cache_core::deps::OpId;
use cache_core::engine::{
    BeginOptimisticWrite, CommitOptimisticWriteResult, DeferOptimisticWriteResult, Engine,
    EngineError, HydrationScope, HydrationWriteResult, InitialClaimOutcome, NetworkWrite,
    NormalizedResponse, QueryRegistration, ReadResult, RollbackOptimisticWriteResult,
    StagedHydrate, StagedWrite, WriteResult,
};
use cache_core::entity_resolver::EntityResolver;
use cache_core::link_patch::{OptimisticLinkPatch, QueryRevalidation};
use cache_core::predicate::{PredicateQueryResult, ProjectionMutation};
use cache_core::query_inspection::QueryInspection;
use cache_core::queue::{
    ClaimedMutation, MutationClaimRequest, MutationClaimToken, MutationUpsertKind,
};
use cache_core::record_selection::cache::RecordSelectionCache;
use cache_core::search::SearchRequest;
use cache_core::store::QueueDiagnosticsAvailability;
use cache_core::value::EntityKey;
use cache_turso::{
    PhysicalResetReason, QueuedMutationCount, SchemaAdoption, TursoStorage,
    TursoStorageCloseOutcome, TursoStorageError, TursoStorageOpenOutcome, Unrecorded, WalPosition,
    count_queued_mutations,
};
use serde::{Deserialize, Serialize};
use soup_filter_cache_adapter::{
    SoupFilterCompileOutcome, WritePassError, WritePassStep, WritePasses, WriteResponse,
    authoritative_projection_mutations, compile_current_filter_request as compile_filter_request,
    dirty_projection_mutations, mail::ProjectionError as MailProjectionError,
    notification_deletion_updates, notification_projection_updates,
    optimistic_notification_updates, optimistic_projection_mutations, write_passes,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use turso_opfs::{OpenResult, OpfsError, OpfsErrorKind, OpfsOwner, Sidecar};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, future_to_promise};

mod authority;
mod calendar;
mod people;
mod salvage;
mod sync;
#[cfg(test)]
mod test;
#[cfg(test)]
mod test_storage;

use salvage::{Crossing, QueueReport, wipe_keeping_queue, wipe_keeping_queue_after};
#[cfg(test)]
use test_storage::{BrowserStorage, TestStorageFault};

/// Interns host-side string operation ids to engine `u64` ids.
#[derive(Default)]
struct OpInterner {
    by_name: HashMap<String, OpId>,
    by_id: HashMap<OpId, String>,
    next: OpId,
}

impl OpInterner {
    fn intern(&mut self, name: &str) -> OpId {
        if let Some(id) = self.by_name.get(name) {
            return *id;
        }
        self.next += 1;
        let id = self.next;
        self.by_name.insert(name.to_string(), id);
        self.by_id.insert(id, name.to_string());
        id
    }

    fn remove(&mut self, name: &str) -> Option<OpId> {
        let id = self.by_name.remove(name)?;
        self.by_id.remove(&id);
        Some(id)
    }

    fn names(&self, ids: impl IntoIterator<Item = OpId>) -> Vec<String> {
        ids.into_iter()
            .filter_map(|id| self.by_id.get(&id).cloned())
            .collect()
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum JsReadResult {
    Hit { data: serde_json::Value },
    Miss,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CacheOpenOutcome {
    OpenedExisting,
    OpenedNew,
    ResetIncompatible,
    ResetCorrupt,
    ResetStorageUncertain,
}

impl CacheOpenOutcome {
    const fn as_str(self) -> &'static str {
        match self {
            Self::OpenedExisting => "opened-existing",
            Self::OpenedNew => "opened-new",
            Self::ResetIncompatible => "reset-incompatible",
            Self::ResetCorrupt => "reset-corrupt",
            Self::ResetStorageUncertain => "reset-storage-uncertain",
        }
    }
}

impl From<TursoStorageOpenOutcome> for CacheOpenOutcome {
    fn from(outcome: TursoStorageOpenOutcome) -> Self {
        match outcome {
            TursoStorageOpenOutcome::OpenedExisting => Self::OpenedExisting,
            TursoStorageOpenOutcome::OpenedNew => Self::OpenedNew,
        }
    }
}

fn recovery_outcome(reason: PhysicalResetReason) -> CacheOpenOutcome {
    match reason {
        PhysicalResetReason::Compatibility => CacheOpenOutcome::ResetIncompatible,
        PhysicalResetReason::Corruption
        | PhysicalResetReason::Codec
        | PhysicalResetReason::Invariant
        | PhysicalResetReason::Integrity => CacheOpenOutcome::ResetCorrupt,
        PhysicalResetReason::StorageFull
        | PhysicalResetReason::TransactionOutcomeUncertain
        | PhysicalResetReason::Io => CacheOpenOutcome::ResetStorageUncertain,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JsWriteContext {
    origin_op_id: Option<String>,
    registration: Option<JsQueryRegistration>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JsQueryRegistration {
    op_id: String,
    #[serde(default)]
    entity_resolvers: Vec<EntityResolver>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsWriteResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    unchanged_views: Option<Vec<String>>,
    /// How long proving `unchanged_views` took, whether or not it succeeded.
    #[serde(skip_serializing_if = "Option::is_none")]
    proof_ms: Option<f64>,
    /// Set when the proof ran and failed, so every view reads again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    proof_failed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    field_changes: Option<Vec<cache_core::field_changes::RecordFieldChange>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    identity_errors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unwritable_response: Option<String>,
    revision: String,
    revision_advanced: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    search_changed_buckets: Option<std::collections::BTreeSet<String>>,
    changed: Vec<String>,
    affected_ops: Vec<String>,
    reset: bool,
    revalidations: Vec<QueryRevalidation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mutation_uuid: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsHydrationWriteResult {
    unchanged_views: Vec<String>,
    search_changed_buckets: std::collections::BTreeSet<String>,
    revision: String,
    revision_advanced: bool,
    changed: Vec<String>,
    affected_ops: Vec<String>,
    reset: bool,
    revalidations: Vec<QueryRevalidation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mutation_uuid: Option<String>,
    /// A write committed between `prepareHydrate` and `commitHydrate`, so the
    /// commit read the projections again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    projections_reread: bool,
    data: Option<serde_json::Value>,
}

/// A network answer to write, as the host sent it.
struct NetworkRequest {
    query: String,
    operation_name: Option<String>,
    variables: serde_json::Map<String, serde_json::Value>,
    data: serde_json::Value,
    identity: Option<String>,
    /// A hydrate's scope, parsed after the projections are read, so a
    /// request that is wrong in both ways fails on its projections first, as
    /// `hydrateQuery` always did. A query write has none.
    scope: Option<HydrationScope>,
}

impl NetworkRequest {
    fn parse(
        query: String,
        operation_name: Option<String>,
        variables: JsValue,
        data: JsValue,
        identity: Option<String>,
    ) -> Result<Self, JsValue> {
        Ok(Self {
            query,
            operation_name,
            variables: parse_variables(variables)?,
            data: json_value_from_js(data)?,
            identity,
            scope: None,
        })
    }

    fn write(&self) -> NetworkWrite<'_> {
        NetworkWrite {
            query: &self.query,
            operation_name: self.operation_name.as_deref(),
            variables: &self.variables,
            data: &self.data,
            identity: self.identity.as_deref(),
        }
    }
}

/// What a prepared write commits as.
enum PreparedKind {
    /// `hydrateQuery`.
    Hydrate,
    /// `writeQuery`: the operation it is about, which its report leaves out,
    /// and the one it registers, with its entity resolvers.
    Query {
        origin: Option<OpId>,
        registration: Option<(OpId, Vec<EntityResolver>)>,
    },
}

/// A write computed by `stageWrite`, of the kind it was prepared as.
enum Staged {
    Hydrate(StagedHydrate),
    Query(StagedWrite),
}

/// A write's projections, read before its write, and where the WAL ended
/// when they were read.
struct PreparedWrite {
    request: NetworkRequest,
    kind: PreparedKind,
    /// The projection passes still to run, one per `stepWrite`.
    passes: Option<WritePasses>,
    projections: Vec<ProjectionMutation>,
    /// The response normalized once for the passes and the write, under
    /// `schema`.
    normalized: Option<NormalizedResponse>,
    schema: std::sync::Arc<cache_core::meta::Schema>,
    wal_position: Option<WalPosition>,
    /// The write itself, computed at `wal_position` by `stageWrite`.
    staged: Option<Staged>,
    /// The write would reset the cache for another account, so its commit
    /// forgets the salvaged queue of the account before. The prepare leaves
    /// it: a close or a crash before the commit keeps the account and its
    /// queue-loss marker.
    forgets_salvage: bool,
}

impl PreparedWrite {
    /// The registration a query write normalizes for, as the engine takes it.
    fn registration(&self) -> Option<QueryRegistration<'_>> {
        match &self.kind {
            PreparedKind::Query {
                registration: Some((op_id, entity_resolvers)),
                ..
            } => Some(QueryRegistration {
                op_id: *op_id,
                entity_resolvers,
            }),
            _ => None,
        }
    }
}

#[derive(Deserialize)]
struct JsInspectionPathSegment {
    field: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsEnqueueOptimisticMutationResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    email_trash_restore:
        Option<soup_filter_cache_adapter::mail::trash_restore::EmailTrashRestoreSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    field_changes: Option<Vec<cache_core::field_changes::RecordFieldChange>>,
    transaction_id: String,
    upsert_kind: JsMutationUpsertKind,
    revision: String,
    revision_advanced: bool,
    changed: Vec<String>,
    affected_ops: Vec<String>,
    reset: bool,
    revalidations: Vec<QueryRevalidation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mutation_uuid: Option<String>,
    initial_claim: JsInitialMutationClaim,
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
enum JsMutationUpsertKind {
    Inserted,
    ReplacedPending { removed_transaction_id: String },
    AppendedAfterActive { active_transaction_id: String },
}

impl From<MutationUpsertKind> for JsMutationUpsertKind {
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

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum JsInitialMutationClaim {
    Claimed { mutation: JsClaimedMutation },
    NotRunnable,
    Failed { error: String },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsClaimedMutation {
    client_metadata: Option<serde_json::Value>,
    transaction_id: String,
    uuid: String,
    superseded: bool,
    requires_confirmation: bool,
    lease_generation: String,
    query: String,
    operation_name: Option<String>,
    variables: serde_json::Value,
    identity: Option<String>,
    attempt_count: u32,
    server_failure_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    enqueued_at_ms: Option<i64>,
}

impl TryFrom<ClaimedMutation> for JsClaimedMutation {
    type Error = JsValue;

    fn try_from(claimed: ClaimedMutation) -> Result<Self, Self::Error> {
        let requires_confirmation = claimed.queued.requires_confirmation();
        let client_metadata = cache_core::queue::decode_optimistic_source(
            &claimed.queued.optimistic.optimistic_data_json,
        )
        .map_err(err_js)?
        .client_metadata;
        let enqueued_at_ms = claimed.queued.mutation.enqueued_at_ms();
        let request = claimed.queued.mutation.request;
        Ok(Self {
            client_metadata,
            transaction_id: claimed.queued.id.to_string(),
            uuid: claimed.queued.uuid.to_string(),
            superseded: claimed.queued.superseded,
            requires_confirmation,
            lease_generation: claimed.lease_generation.to_string(),
            query: request.query,
            operation_name: request.operation_name,
            variables: serde_json::from_str(&request.variables_json).map_err(err_js)?,
            identity: request.identity,
            attempt_count: claimed.queued.mutation.attempt_count,
            server_failure_count: claimed.queued.mutation.server_failure_count,
            enqueued_at_ms,
        })
    }
}

/// Queue ids and lease generations cross the boundary as strings because JS
/// numbers lose precision past 2^53.
fn parse_u64(value: &str, label: &str) -> Result<u64, JsValue> {
    value
        .parse::<u64>()
        .map_err(|_| err_js(format!("invalid {label} `{value}`")))
}

fn parse_transaction_id(id: &str) -> Result<u64, JsValue> {
    parse_u64(id, "optimistic transaction id")
}

fn parse_timestamp(value: f64, label: &str) -> Result<i64, JsValue> {
    if !value.is_finite()
        || value.fract() != 0.0
        || value < i64::MIN as f64
        || value >= i64::MAX as f64
    {
        return Err(err_js(format!("invalid {label} `{value}`")));
    }
    Ok(value as i64)
}

#[cfg(not(test))]
type BrowserStorage = TursoStorage;
type BrowserEngine = Engine<BrowserStorage>;

#[cfg(not(test))]
fn wrap_storage(storage: TursoStorage) -> BrowserStorage {
    storage
}

#[cfg(test)]
fn wrap_storage(storage: TursoStorage) -> BrowserStorage {
    BrowserStorage::new(storage)
}

#[cfg(not(test))]
fn unwrap_storage(storage: BrowserStorage) -> TursoStorage {
    storage
}

#[cfg(test)]
fn unwrap_storage(storage: BrowserStorage) -> TursoStorage {
    storage.into_inner()
}

#[cfg(not(test))]
fn turso_storage(storage: &BrowserStorage) -> &TursoStorage {
    storage
}

#[cfg(test)]
fn turso_storage(storage: &BrowserStorage) -> &TursoStorage {
    storage.inner()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct JsEntityFilterRequest {
    live_query: Option<soup_filter_cache_adapter::live_query::LiveQueryRequest>,
    filters: serde_json::Value,
    sort_method: String,
    sort_direction: String,
    limit: u16,
    baseline: Option<Vec<JsPredicateBaselineEntry>>,
    mail: Option<soup_filter_cache_adapter::mail::PageRequest>,
    /// Orders a `PROPERTY` sort by this property; absent for timestamp sorts.
    #[serde(default)]
    property_sort: Option<soup_filter_cache_adapter::property_sort::PropertySort>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct JsPredicateBaselineEntry {
    key: String,
    /// The sort timestamp; for a property sort, the row's update time.
    sort_timestamp: String,
    /// A property sort's key for the row; absent when it has none.
    #[serde(default)]
    sort_primary: Option<i64>,
}

impl JsPredicateBaselineEntry {
    fn into_entry(
        self,
        property_sort: bool,
        sort_direction: &str,
    ) -> Result<
        cache_core::predicate::reconciliation::PredicateBaselineEntry,
        soup_filter_cache_adapter::SoupFilterCacheAdapterError,
    > {
        if property_sort {
            return soup_filter_cache_adapter::property_sort::property_sort_baseline_entry(
                self.key,
                self.sort_primary,
                &self.sort_timestamp,
                sort_direction,
            );
        }
        soup_filter_cache_adapter::reconciliation_baseline_entry(self.key, &self.sort_timestamp)
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum JsEntityFilterResult {
    LiveQuery {
        #[serde(flatten)]
        update: cache_core::engine::live_query::LiveQueryUpdate,
        /// How a property-sorted query was answered (`TursoStorage::take_sort_plan`).
        #[serde(rename = "sortPlan", skip_serializing_if = "Option::is_none")]
        sort_plan: Option<&'static str>,
    },
    Reconciled {
        revision: String,
        keys: Vec<String>,
        #[serde(rename = "retainedKeys")]
        retained_keys: Vec<String>,
        optimistic: bool,
        #[serde(rename = "sortPlan", skip_serializing_if = "Option::is_none")]
        sort_plan: Option<&'static str>,
    },
    Complete {
        revision: String,
        keys: Vec<String>,
        optimistic: bool,
        #[serde(rename = "sortPlan", skip_serializing_if = "Option::is_none")]
        sort_plan: Option<&'static str>,
    },
    Unsupported,
    Incomplete {
        revision: String,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsRecordSelectionResult {
    revision: String,
    records: Vec<cache_core::record_selection::SelectedRecord>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsAffectedOperationsResult {
    revision: String,
    affected_ops: Vec<String>,
}

#[derive(Serialize)]
struct JsRevisionResult {
    revision: String,
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
enum JsDeferOptimisticWriteResult {
    Deferred,
    DiscardedSuperseded {
        replacement_transaction_id: String,
        #[serde(flatten)]
        result: JsWriteResult,
    },
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
enum JsCommitOptimisticWriteResult {
    Failed {
        error: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        replacement_transaction_id: Option<String>,
        #[serde(flatten)]
        result: JsWriteResult,
    },
    Committed {
        #[serde(flatten)]
        result: JsWriteResult,
    },
    CommittedSuperseded {
        replacement_transaction_id: String,
        #[serde(flatten)]
        result: JsWriteResult,
    },
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
enum JsRollbackOptimisticWriteResult {
    RolledBack {
        #[serde(flatten)]
        result: JsWriteResult,
    },
    DiscardedSuperseded {
        replacement_transaction_id: String,
        #[serde(flatten)]
        result: JsWriteResult,
    },
}

fn js_write_result(result: WriteResult, ops: &OpInterner) -> JsWriteResult {
    JsWriteResult {
        unchanged_views: None,
        proof_ms: None,
        proof_failed: false,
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
    }
}

struct CacheState {
    selections: RecordSelectionCache,
    engine: Option<BrowserEngine>,
    sidecar: Sidecar,
    /// Whether the side file holds the loss this open reported.
    loss_to_tell: bool,
    mail_generation: String,
    scope: String,
    hot_capacity: Option<u32>,
    reset_required: bool,
    /// The streamed sync run in progress, if any (one per database).
    sync_run: Option<cache_core::sync::SyncRun>,
    /// A write whose projections were computed and whose write is still to
    /// run (`prepareHydrate` or `prepareWrite`, then the commit).
    prepared_write: Option<PreparedWrite>,
    /// How many times a write computed its projections (tests only).
    #[cfg(test)]
    projection_reads: usize,
    /// How many writes committed what they staged (tests only).
    #[cfg(test)]
    staged_commits: usize,
    /// How many writes were staged (tests only).
    #[cfg(test)]
    stages_kept: usize,
}

impl CacheState {
    fn ensure_callable(&self) -> Result<(), JsValue> {
        if self.reset_required {
            Err(reset_required_js_error())
        } else if self.engine.is_none() {
            Err(closed_js_error())
        } else {
            Ok(())
        }
    }

    /// How the property-sorted query just answered was read, taken so it
    /// cannot outlive its request; `None` for any other query.
    fn sort_plan(&mut self, property_sort: bool) -> Result<Option<&'static str>, JsValue> {
        let plan = turso_storage(self.engine_mut()?.storage()).take_sort_plan();
        Ok(plan.filter(|_| property_sort))
    }

    fn engine_mut(&mut self) -> Result<&mut BrowserEngine, JsValue> {
        self.ensure_callable()?;
        Ok(self
            .engine
            .as_mut()
            .expect("callable cache state contains an engine"))
    }

    /// Keep stored projection inputs out of writes that will reset the cache
    /// (the hosts' shared rule, `reuses_stored_identity`). The engine still
    /// owns the identity reset and operation invalidation; this host's step
    /// before it forgets the salvaged queue of the account before this one,
    /// which a write in slices leaves to its commit (`forgets_salvage`).
    async fn can_reuse_stored_identity(&mut self, identity: Option<&str>) -> Result<bool, JsValue> {
        let result = soup_filter_cache_adapter::host_projections::reuses_stored_identity(
            self.engine_mut()?,
            identity,
        )
        .await;
        self.engine_result(result)
    }

    /// Forgets the salvaged queue of the account before this one, as a write
    /// that resets the cache for another account does just before it writes.
    /// A hydrate whose scope the engine will reject resets nothing, so it
    /// forgets nothing either.
    async fn forget_salvage_before_reset(
        &mut self,
        forgets: bool,
        request: &NetworkRequest,
    ) -> Result<(), JsValue> {
        if !forgets {
            return Ok(());
        }
        if let Some(scope) = &request.scope {
            let identity = request.identity.as_deref();
            let admits = self
                .engine_mut()?
                .admits_hydration_scope(identity, scope)
                .await;
            if !self.engine_result(admits)? {
                return Ok(());
            }
        }
        salvage::forget(&self.sidecar).await
    }

    /// Storage may have changed in a way this connection's WAL position
    /// does not show (another instance reset it, or the database was
    /// replaced): a kept hydrate reads its projections again when it commits.
    fn forget_prepared_projections(&mut self) {
        if let Some(prepared) = &mut self.prepared_write {
            prepared.wal_position = None;
            prepared.staged = None;
        }
    }

    /// Where the WAL ends, or `None` when it can't be read, which makes a
    /// prepared write read its projections again.
    fn wal_position(&self) -> Option<WalPosition> {
        let engine = self.engine.as_ref()?;
        turso_storage(engine.storage()).wal_position().ok()
    }

    /// Starts a write's projection passes: the rows its response sets
    /// itself, and whether the passes may reuse what storage holds for the
    /// identity, with whether the write resets the cache for another account
    /// (`forgets_salvage`). Every pass only reads storage.
    async fn write_passes_for(
        &mut self,
        request: &NetworkRequest,
    ) -> Result<(WritePasses, bool), JsValue> {
        #[cfg(test)]
        {
            self.projection_reads += 1;
        }
        let projections = authoritative_projection_mutations(
            &self.engine_mut()?.schema_snapshot(),
            &request.query,
            request.operation_name.as_deref(),
            &request.data,
        )
        .map_err(err_js)?;
        let reuse_stored_identity = self
            .can_reuse_stored_identity(request.identity.as_deref())
            .await?;
        Ok((
            WritePasses::new(reuse_stored_identity, projections),
            !reuse_stored_identity,
        ))
    }

    /// The projection rows a write's response changes, every pass at once.
    /// `normalized` must be current for the engine's schema.
    async fn write_projections(
        &mut self,
        request: &NetworkRequest,
        normalized: Option<&NormalizedResponse>,
    ) -> Result<Vec<ProjectionMutation>, JsValue> {
        let (mut passes, forgets_salvage) = self.write_passes_for(request).await?;
        self.forget_salvage_before_reset(forgets_salvage, request)
            .await?;
        let schema = self.engine_mut()?.schema_snapshot();
        // The passes share one normalization of the response.
        let response = write_response(&schema, request, normalized);
        loop {
            let step = passes.step(self.engine_mut()?, &response).await;
            if let WritePassStep::Done(projections) = self.write_passes_result(step)? {
                return Ok(projections);
            }
        }
    }

    /// Normalizes a hydrate's response and reads the rows it sets itself;
    /// the projection passes run later, one per `step_write`.
    async fn prepare_hydrate(
        &mut self,
        mut request: NetworkRequest,
        hydration_scope: JsValue,
    ) -> Result<PreparedWrite, JsValue> {
        // Read now: the host may change its scope object after this resolves.
        let scope = serde_wasm_bindgen::from_value(hydration_scope);
        let wal_position = self.wal_position();
        let engine = self.engine_mut()?;
        let schema = engine.schema_snapshot();
        // A response that fails to normalize fails the write, which reports it.
        let normalized = engine.normalize_network(None, request.write()).ok();
        let (mut passes, forgets_salvage) = self.write_passes_for(&request).await?;
        request.scope = match scope {
            Ok(scope) => scope,
            Err(error) => {
                // A request wrong in both ways fails on its projections
                // first, as the whole hydrate does.
                let response = write_response(&schema, &request, normalized.as_ref());
                loop {
                    let step = passes.step(self.engine_mut()?, &response).await;
                    if let WritePassStep::Done(_) = self.write_passes_result(step)? {
                        return Err(err_js(error));
                    }
                }
            }
        };
        Ok(PreparedWrite {
            request,
            kind: PreparedKind::Hydrate,
            passes: Some(passes),
            projections: Vec::new(),
            normalized,
            schema,
            wal_position,
            staged: None,
            forgets_salvage,
        })
    }

    /// Normalizes a query write's response for its registration and reads
    /// the rows it sets itself; the projection passes run later, one per
    /// `step_write`.
    async fn prepare_query_write(
        &mut self,
        request: NetworkRequest,
        kind: PreparedKind,
    ) -> Result<PreparedWrite, JsValue> {
        let wal_position = self.wal_position();
        let schema = self.engine_mut()?.schema_snapshot();
        let mut prepared = PreparedWrite {
            request,
            kind,
            passes: None,
            projections: Vec::new(),
            normalized: None,
            schema,
            wal_position,
            staged: None,
            forgets_salvage: false,
        };
        // One normalization serves the passes and the write. A response that
        // fails it takes the path that normalizes twice, which reports its
        // error where it always has.
        let registration = prepared.registration();
        let write = prepared.request.write();
        let normalized = self
            .engine
            .as_mut()
            .and_then(|engine| engine.normalize_network(registration, write).ok());
        prepared.normalized = normalized;
        let (passes, forgets_salvage) = self.write_passes_for(&prepared.request).await?;
        prepared.passes = Some(passes);
        prepared.forgets_salvage = forgets_salvage;
        Ok(prepared)
    }

    /// Runs a prepared write's next projection pass, and says whether one
    /// ran. None runs once they all ran, or once storage or the schema
    /// changed since the prepare: the commit then reads the projections
    /// again, whole.
    async fn step_write(&mut self, prepared: &mut PreparedWrite) -> Result<bool, JsValue> {
        let Some(passes) = prepared.passes.as_mut() else {
            return Ok(false);
        };
        let schema = self.engine_mut()?.schema_snapshot();
        if prepared.wal_position.is_none()
            || self.wal_position() != prepared.wal_position
            || !std::sync::Arc::ptr_eq(&schema, &prepared.schema)
        {
            prepared.passes = None;
            prepared.wal_position = None;
            return Ok(false);
        }
        let response = write_response(
            &prepared.schema,
            &prepared.request,
            prepared.normalized.as_ref(),
        );
        let step = passes.step(self.engine_mut()?, &response).await;
        if let WritePassStep::Done(projections) = self.write_passes_result(step)? {
            prepared.projections = projections;
            prepared.passes = None;
        }
        Ok(true)
    }

    /// Computes a prepared write while it only reads, after any projection
    /// passes still to run. It stages nothing when storage changed since the
    /// prepare, or the engine says the write must run whole; the commit then
    /// does what it always did. A failed read fails the write with the error
    /// the whole write reports, reset marker included.
    async fn stage_write(&mut self, prepared: &mut PreparedWrite) -> Result<(), JsValue> {
        prepared.staged = None;
        while self.step_write(prepared).await? {}
        if prepared.wal_position.is_none() || self.wal_position() != prepared.wal_position {
            return Ok(());
        }
        let Some(engine) = self.engine.as_mut() else {
            return Ok(());
        };
        let staged = match prepared.kind {
            PreparedKind::Hydrate => engine
                .stage_normalized_hydrate(
                    prepared.request.write(),
                    &mut prepared.normalized,
                    prepared.request.scope.as_ref(),
                    &prepared.projections,
                )
                .await
                .map(|staged| staged.map(Staged::Hydrate)),
            PreparedKind::Query { .. } => engine
                .stage_write(
                    prepared.request.write(),
                    &mut prepared.normalized,
                    &prepared.projections,
                )
                .await
                .map(|staged| staged.map(Staged::Query)),
        };
        let staged = self.engine_result(staged)?;
        // Staging only reads, so the WAL cannot have moved; check anyway.
        if self.wal_position() == prepared.wal_position {
            #[cfg(test)]
            {
                self.stages_kept += usize::from(staged.is_some());
            }
            prepared.staged = staged;
        }
        Ok(())
    }

    /// Runs any projection passes still to run, and says whether a write
    /// committed since the projections were read, so they must be read again.
    /// Hands back the staged write when it still commits as it is: storage
    /// did not move and the engine says it is current.
    async fn finish_passes(
        &mut self,
        prepared: &mut PreparedWrite,
    ) -> Result<(bool, Option<Staged>), JsValue> {
        self.ensure_callable()?;
        while self.step_write(prepared).await? {}
        let projections_reread =
            prepared.wal_position.is_none() || self.wal_position() != prepared.wal_position;
        let engine = self.engine_mut()?;
        let staged = prepared
            .staged
            .take()
            .filter(|_| !projections_reread)
            .filter(|staged| match staged {
                Staged::Hydrate(staged) => engine.staged_hydrate_current(staged),
                Staged::Query(staged) => engine.staged_write_current(staged),
            });
        Ok((projections_reread, staged))
    }

    /// The prepared normalization while the schema is the one it was made
    /// under, and the projections, read again first when storage moved.
    async fn whole_write_inputs(
        &mut self,
        prepared: &mut PreparedWrite,
        projections_reread: bool,
    ) -> Result<Option<NormalizedResponse>, JsValue> {
        let schema = self.engine_mut()?.schema_snapshot();
        let normalized = prepared
            .normalized
            .take()
            .filter(|_| std::sync::Arc::ptr_eq(&schema, &prepared.schema));
        if projections_reread {
            prepared.projections = self
                .write_projections(&prepared.request, normalized.as_ref())
                .await?;
        }
        Ok(normalized)
    }

    /// Writes a prepared hydrate, after any projection passes still to run.
    /// When a write committed since its projections were read, it reads them
    /// again first. A staged write commits as it is while storage and the
    /// engine are unchanged.
    async fn commit_hydrate(
        &mut self,
        mut prepared: PreparedWrite,
        ops: &RefCell<OpInterner>,
    ) -> Result<JsHydrationWriteResult, JsValue> {
        if !matches!(prepared.kind, PreparedKind::Hydrate) {
            return Err(err_js("the prepared write is not a hydrate"));
        }
        let (projections_reread, staged) = self.finish_passes(&mut prepared).await?;
        self.forget_salvage_before_reset(prepared.forgets_salvage, &prepared.request)
            .await?;
        if let Some(Staged::Hydrate(staged)) = staged {
            let result = self
                .engine_mut()?
                .commit_staged_hydrate(staged, prepared.projections)
                .await;
            let result = self.engine_result(result)?;
            #[cfg(test)]
            {
                self.staged_commits += 1;
            }
            return self.hydration_result(result, false, ops).await;
        }
        let normalized = self
            .whole_write_inputs(&mut prepared, projections_reread)
            .await?;
        let PreparedWrite {
            request,
            projections,
            ..
        } = prepared;
        let write = request.write();
        let engine = self.engine_mut()?;
        let result = match (&request.scope, normalized) {
            (Some(scope), Some(normalized)) => {
                engine
                    .hydrate_normalized_query_in_scope(write, normalized, scope, projections)
                    .await
            }
            (Some(scope), None) => {
                engine
                    .hydrate_query_in_scope(write, scope, projections)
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
                        write.query,
                        write.operation_name,
                        write.variables,
                        write.data,
                        write.identity,
                        projections,
                    )
                    .await
            }
        };
        let result = self.engine_result(result)?;
        self.hydration_result(result, projections_reread, ops).await
    }

    /// Writes a prepared query write as `writeQuery` issued now would, after
    /// any projection passes still to run, and proves which live views it
    /// left as they were. A staged write commits as it is while storage and
    /// the engine are unchanged; otherwise it is written whole, reading the
    /// projections again first when storage moved.
    async fn commit_query_write(
        &mut self,
        mut prepared: PreparedWrite,
        ops: &RefCell<OpInterner>,
    ) -> Result<JsWriteResult, JsValue> {
        let PreparedKind::Query { origin, .. } = prepared.kind else {
            return Err(err_js("the prepared write is not a query write"));
        };
        let (projections_reread, staged) = self.finish_passes(&mut prepared).await?;
        self.forget_salvage_before_reset(prepared.forgets_salvage, &prepared.request)
            .await?;
        let result = if let Some(Staged::Query(staged)) = staged {
            let result = self
                .engine_mut()?
                .commit_staged_write(staged, origin, prepared.projections)
                .await;
            #[cfg(test)]
            {
                self.staged_commits += usize::from(result.is_ok());
            }
            result
        } else {
            let normalized = self
                .whole_write_inputs(&mut prepared, projections_reread)
                .await?;
            let projections = std::mem::take(&mut prepared.projections);
            let registration = prepared.registration();
            let input = prepared.request.write();
            let engine = self.engine_mut()?;
            match normalized {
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
        };
        let result = self.engine_result(result)?;
        let mut written = js_write_result(result, &ops.borrow());
        // The live views this write left as they were, which a hydrate
        // already reports, so their readers skip a read. Optional: a failed
        // proof leaves every view to read again.
        if written.revision_advanced
            && !written.reset
            && let Ok(engine) = self.engine_mut()
        {
            let started = crate::query_telemetry::now_ms();
            let proof = engine.unchanged_observed_windows().await;
            written.proof_failed = proof.is_err();
            written.unchanged_views = proof.ok();
            written.proof_ms = Some(crate::query_telemetry::now_ms() - started);
        }
        Ok(written)
    }

    async fn hydration_result(
        &mut self,
        result: HydrationWriteResult,
        projections_reread: bool,
        ops: &RefCell<OpInterner>,
    ) -> Result<JsHydrationWriteResult, JsValue> {
        // A failed optional proof must still deliver the committed write and broad invalidation.
        let unchanged_views = self
            .engine_mut()?
            .unchanged_observed_windows()
            .await
            .unwrap_or_default();
        Ok(JsHydrationWriteResult {
            unchanged_views,
            search_changed_buckets: result.search_changed_buckets,
            revision: result.write_result.revision.to_string(),
            revision_advanced: result.write_result.revision_advanced,
            changed: result
                .write_result
                .changed
                .into_iter()
                .map(|key| key.0.into_owned())
                .collect(),
            affected_ops: ops.borrow().names(result.write_result.affected_ops),
            reset: result.write_result.reset,
            revalidations: result.write_result.revalidations,
            mutation_uuid: result.write_result.mutation_uuid,
            projections_reread,
            data: result.data,
        })
    }

    fn engine_result<T>(
        &mut self,
        result: Result<T, EngineError<TursoStorageError>>,
    ) -> Result<T, JsValue> {
        result.map_err(|error| self.engine_error(error))
    }

    fn projection_failure(
        &mut self,
        failure: soup_filter_cache_adapter::host_projections::ProjectionFailure<TursoStorageError>,
    ) -> JsValue {
        use soup_filter_cache_adapter::host_projections::ProjectionFailure;
        match failure {
            ProjectionFailure::Engine(error) => self.engine_error(error),
            ProjectionFailure::Adapter(error) => err_js(error),
            ProjectionFailure::Passes(WritePassError::Notification(error)) => err_js(error),
            ProjectionFailure::Passes(WritePassError::Projection(error))
            | ProjectionFailure::Projection(error) => self.mail_projection_error(error),
        }
    }

    fn mail_projection_error(&mut self, error: MailProjectionError<TursoStorageError>) -> JsValue {
        match error {
            MailProjectionError::Storage(error) => self.engine_error(EngineError::Storage(error)),
            MailProjectionError::Adapter(error) => err_js(error),
        }
    }

    fn write_passes_result<T>(
        &mut self,
        result: Result<T, WritePassError<TursoStorageError>>,
    ) -> Result<T, JsValue> {
        result.map_err(|error| match error {
            WritePassError::Notification(error) => err_js(error),
            WritePassError::Projection(error) => self.mail_projection_error(error),
        })
    }

    fn engine_error(&mut self, error: EngineError<TursoStorageError>) -> JsValue {
        if engine_error_requires_reset(&error) {
            self.reset_required = true;
            reset_required_js_error()
        } else {
            err_js(error)
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsWalCheckpoint {
    ran: bool,
    wal_frames: u64,
    backfilled_frames: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsAttachmentFactsStep {
    documents: u64,
    done: bool,
    ran: bool,
}

#[wasm_bindgen]
pub struct CacheEngine {
    state: Rc<Mutex<CacheState>>,
    ops: Rc<RefCell<OpInterner>>,
}

fn database_identity(scope: &str) -> String {
    cache_database_name(scope, cache_turso::STORAGE_SCHEMA_VERSION)
}

/// Whether `identity` names one of this scope's databases that this build does
/// not open and that no newer build could want: the unversioned name once this
/// build's versions have moved past it, or another name for versions no newer
/// than this build's. A newer version belongs to a build that may come back,
/// for example after a rollback, so it is never stale.
fn is_stale_identity(scope: &str, identity: &str) -> bool {
    let unversioned = legacy_cache_database_name(scope);
    let version = if identity == unversioned {
        Some(UNVERSIONED_STORAGE_VERSIONS)
    } else {
        storage_version(&unversioned, identity)
    };
    let own = (
        CACHE_SCHEMA_COMPATIBILITY_EPOCH,
        CACHE_FORMAT_VERSION,
        cache_turso::STORAGE_SCHEMA_VERSION,
    );
    identity != database_identity(scope) && version.is_some_and(|version| version <= own)
}

/// The `(epoch, format, storage)` versions embedded in a scope's database name.
fn storage_version(unversioned: &str, identity: &str) -> Option<(u32, u32, u32)> {
    let mut parts = identity
        .strip_prefix(unversioned)?
        .strip_prefix(":s")?
        .split('.');
    let number = |part: &str| -> Option<u32> {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let epoch = number(parts.next()?)?;
    let format = number(parts.next()?.strip_prefix('v')?)?;
    let storage = number(parts.next()?.strip_prefix('t')?)?;
    parts.next().is_none().then_some((epoch, format, storage))
}

thread_local! {
    static RUNTIME_SCHEMA: std::cell::RefCell<Option<std::sync::Arc<cache_core::meta::Schema>>> = const { std::cell::RefCell::new(None) };
}

/// The bundled schema's tables, parsed from its SDL when this engine was built.
static BUNDLED_SCHEMA_TABLES: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/bundled_schema.postcard"));
/// The hash `from_artifact` gave those tables when they were built.
static BUNDLED_SCHEMA_HASH: &str = include_str!(concat!(env!("OUT_DIR"), "/bundled_schema.hash"));

/// Installs a schema other than the bundled one, once per worker, before
/// opening its engine. The app's own worker needs no call: engines use the
/// bundled schema, decoded from tables built with this binary.
#[wasm_bindgen(js_name = configureCacheSchema)]
pub fn configure_cache_schema(schema_sdl: &str) -> Result<(), JsValue> {
    let schema = cache_core::meta::Schema::from_sdl(schema_sdl).map_err(err_js)?;
    RUNTIME_SCHEMA.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some(existing) = slot.as_ref() {
            if existing.hash() != schema.hash() {
                return Err(err_js("schema changed within a running cache worker"));
            }
        } else {
            *slot = Some(schema);
        }
        Ok(())
    })
}

/// Records the browser engine keeps decoded in its hot tier when the host
/// names no capacity. Lower than `cache_core`'s default because wasm linear
/// memory never shrinks: the tier fills during a large initial hydration, and
/// at 10,000 records it held about 50 MB of the worker's peak, while reads it
/// misses are answered from the database's page cache.
const BROWSER_HOT_CAPACITY: usize = 2_500;

/// The schema for the next engine: the one `configureCacheSchema` installed,
/// or else the bundled one. Decoding its tables costs a fraction of parsing its
/// SDL, which was a large part of starting an engine; they were sorted,
/// validated and hashed when the engine was built, so it only decodes them.
/// The worker keeps the bundled schema only once an engine is built with it
/// (`adopted_engine`), so a caller whose open was refused can still configure
/// another schema.
fn runtime_schema() -> Result<std::sync::Arc<cache_core::meta::Schema>, JsValue> {
    match RUNTIME_SCHEMA.with(|slot| slot.borrow().clone()) {
        Some(schema) => Ok(schema),
        None => decode_bundled_schema(),
    }
}

fn decode_bundled_schema() -> Result<std::sync::Arc<cache_core::meta::Schema>, JsValue> {
    let tables = postcard::from_bytes(BUNDLED_SCHEMA_TABLES).map_err(err_js)?;
    cache_core::meta::Schema::from_build_output(tables, BUNDLED_SCHEMA_HASH.to_owned())
        .map_err(err_js)
}

/// What adopting the worker's schema did to an opened cache, for the host's
/// open span (`TursoStorage::adopt_schema`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsSchemaChange {
    /// `unchanged`, or the tier's name.
    change: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    reset_reason: Option<&'static str>,
    changed_types: usize,
    dropped_records: u64,
    incomplete_documents: u64,
    retired_overlays: u64,
    adopt_ms: f64,
}

impl JsSchemaChange {
    fn new(adoption: &SchemaAdoption, adopt_ms: f64) -> Self {
        Self {
            change: adoption.outcome(),
            reset_reason: adoption.reset_reason().map(<&'static str>::from),
            changed_types: match &adoption.change {
                Some(cache_core::schema_change::Tier::Types { changed, .. }) => changed.len(),
                Some(_) | None => 0,
            },
            dropped_records: adoption.dropped_records,
            incomplete_documents: adoption.incomplete_documents,
            retired_overlays: adoption.retired_overlays,
            adopt_ms,
        }
    }
}

/// An engine over storage brought to the worker's schema, and what opening
/// that storage did.
struct Adopted {
    engine: BrowserEngine,
    sidecar: Sidecar,
    outcome: CacheOpenOutcome,
    queue: QueueReport,
    change: JsSchemaChange,
}

/// Brings freshly opened storage to the worker's schema and builds its engine
/// with the schema adoption returns: the worker's plus the stored definitions
/// kept records may still hold values of. A cache that cannot take the schema
/// is wiped as a recovery wipe is, keeping its queue, and opened again under
/// the same owner lock; the queue's import gives it the wiped one's stored
/// schema, so the adoption after it treats the queue as it would have there.
async fn adopted_engine(
    scope: &str,
    opened: OpenedStorage,
    hot_capacity: Option<u32>,
    schema: std::sync::Arc<cache_core::meta::Schema>,
) -> Result<Adopted, JsValue> {
    // A schema configured while storage opened wins, as it always has.
    let incoming = RUNTIME_SCHEMA.with(|slot| slot.borrow_mut().get_or_insert(schema).clone());
    let inputs = soup_filter_cache_adapter::projection_inputs();
    let started = js_sys::Date::now();
    let OpenedStorage {
        storage,
        sidecar,
        outcome,
        queue,
    } = opened;
    let (storage, sidecar, outcome, queue, adoption) =
        match storage.adopt_schema(&incoming, &inputs, Unrecorded::Guess) {
            Ok(adoption) => (storage, sidecar, outcome, queue, adoption),
            Err(error) if error.requires_physical_reset() => {
                let reset = error
                    .physical_reset_reason()
                    .map_or(CacheOpenOutcome::ResetIncompatible, recovery_outcome);
                // The wipe reads the side file again, and a worker that dies
                // after it must find there what this open lost.
                let queue = queue.noted_in(&sidecar).await;
                let owner = match storage.try_close().map_err(err_js)? {
                    TursoStorageCloseOutcome::Healthy(closed) => closed.preserve(),
                    TursoStorageCloseOutcome::ResetRequired(closed) => closed.preserve_for_wipe(),
                }
                .map_err(err_js)?;
                let (owner, crossing) = wipe_keeping_queue_after(scope, owner, &queue).await?;
                let reopened = open_storage(scope, owner, crossing).await?;
                let storage = reopened.storage;
                match storage.adopt_schema(&incoming, &inputs, Unrecorded::Guess) {
                    Ok(adoption) => (
                        storage,
                        reopened.sidecar,
                        reset,
                        queue.then(reopened.queue),
                        adoption,
                    ),
                    Err(_) => {
                        let owner = close_storage(scope, wrap_storage(storage), true).await?;
                        owner.release().await.map_err(err_js)?;
                        return Err(reset_required_js_error());
                    }
                }
            }
            Err(error) => {
                let owner = close_storage(scope, wrap_storage(storage), false).await?;
                owner.release().await.map_err(err_js)?;
                return Err(err_js(error));
            }
        };
    let change = JsSchemaChange::new(&adoption, js_sys::Date::now() - started);
    let engine = Engine::with_schema(
        wrap_storage(storage),
        hot_capacity.map_or(BROWSER_HOT_CAPACITY, |c| c as usize),
        adoption.schema,
    )
    .with_optimistic_replay(soup_filter_cache_adapter::task_dependency::replay);
    Ok(Adopted {
        engine,
        sidecar,
        outcome,
        queue,
        change,
    })
}

fn validate_hot_capacity(hot_capacity: Option<u32>) -> Result<(), JsValue> {
    if hot_capacity == Some(0) {
        Err(err_js("hot capacity must be greater than zero"))
    } else {
        Ok(())
    }
}

async fn open_owner(owner: OpfsOwner) -> Result<OpenResult, JsValue> {
    match owner.open().await {
        Ok(opened) => Ok(opened),
        Err(failure) => {
            let error = storage_err_js(failure.error());
            if let Some(owner) = failure.into_owner() {
                owner.release().await.map_err(err_js)?;
            }
            Err(error)
        }
    }
}

struct OpenedStorage {
    storage: TursoStorage,
    sidecar: Sidecar,
    outcome: CacheOpenOutcome,
    queue: QueueReport,
}

/// Opens `owner`'s database, then queues in it what `crossing` carries.
async fn open_storage(
    scope: &str,
    owner: OpfsOwner,
    crossing: Crossing,
) -> Result<OpenedStorage, JsValue> {
    let sidecar = owner.sidecar();
    let (mut storage, outcome, crossing) = open_or_wipe(scope, owner, &sidecar, crossing).await?;
    match crossing.finish(&sidecar, &mut storage).await {
        Ok(queue) => Ok(OpenedStorage {
            storage,
            sidecar,
            outcome,
            queue,
        }),
        Err(error) => {
            release_storage(storage).await?;
            Err(error)
        }
    }
}

/// Closes a database nothing was served from and lets its lock go.
async fn release_storage(storage: TursoStorage) -> Result<(), JsValue> {
    let owner = match storage.try_close().map_err(err_js)? {
        TursoStorageCloseOutcome::Healthy(closed) => closed.preserve(),
        TursoStorageCloseOutcome::ResetRequired(closed) => closed.preserve_for_wipe(),
    };
    owner.map_err(err_js)?.release().await.map_err(err_js)
}

async fn open_or_wipe(
    scope: &str,
    owner: OpfsOwner,
    sidecar: &Sidecar,
    crossing: Crossing,
) -> Result<(TursoStorage, CacheOpenOutcome, Crossing), JsValue> {
    let owner = salvage::doubt_torn(owner, sidecar).await?;
    let (owner, reset_outcome, crossing) = match open_owner(owner).await? {
        OpenResult::Ready(session) => {
            let connected = session.connect().map_err(err_js)?;
            match TursoStorage::from_opfs_session_with_outcome(connected, scope) {
                Ok((storage, outcome)) => return Ok((storage, outcome.into(), crossing)),
                Err(failure) => {
                    let error = failure.error();
                    let owner = failure.preserve().map_err(err_js)?;
                    let Some(reason) = error.physical_reset_reason() else {
                        owner.release().await.map_err(err_js)?;
                        return Err(err_js(error));
                    };
                    // Reading the queue opens the files again, so the recovered
                    // queue never depends on what this open already did.
                    let (owner, read) = wipe_keeping_queue(scope, owner).await?;
                    (owner, recovery_outcome(reason), crossing.then(read))
                }
            }
        }
        OpenResult::ResetRequired(session) => {
            let owner = session
                .reset()
                .await
                .map_err(|failure| storage_err_js(failure.error()))?;
            let outcome = CacheOpenOutcome::ResetStorageUncertain;
            (owner, outcome, crossing.torn())
        }
    };

    match open_owner(owner).await? {
        OpenResult::Ready(session) => {
            let connected = session.connect().map_err(err_js)?;
            match TursoStorage::from_opfs_session(connected, scope) {
                Ok(storage) => Ok((storage, reset_outcome, crossing)),
                Err(failure) => {
                    let reset_required = failure.error().requires_physical_reset();
                    let owner = failure
                        .reset()
                        .await
                        .map_err(|failure| storage_err_js(failure.error()))?;
                    owner.release().await.map_err(err_js)?;
                    Err(if reset_required {
                        reset_required_js_error()
                    } else {
                        err_js("cache storage initialization failed")
                    })
                }
            }
        }
        OpenResult::ResetRequired(session) => {
            let owner = session
                .reset()
                .await
                .map_err(|failure| storage_err_js(failure.error()))?;
            owner.release().await.map_err(err_js)?;
            Err(reset_required_js_error())
        }
    }
}

/// Waits until the caller may touch storage while this owner holds the lock.
/// Holding the lock only proves no other engine uses the files; the browser
/// coordinator must also record that this engine's epoch may change them.
async fn await_storage_grant(
    owner: OpfsOwner,
    grant: &js_sys::Function,
) -> Result<OpfsOwner, JsValue> {
    let granted = match grant.call0(&JsValue::UNDEFINED) {
        Ok(value) => JsFuture::from(js_sys::Promise::resolve(&value)).await,
        Err(error) => Err(error),
    };
    match granted {
        Ok(_) => Ok(owner),
        Err(error) => {
            owner.release().await.map_err(err_js)?;
            Err(error)
        }
    }
}

async fn acquire_storage(
    scope: &str,
    recovery_wipe: bool,
    storage_grant: Option<&js_sys::Function>,
    if_available: bool,
) -> Result<OpenedStorage, JsValue> {
    let identity = database_identity(scope);
    let owner = if if_available {
        OpfsOwner::try_acquire(&identity)
            .await
            .map_err(err_js)?
            .ok_or_else(owner_lock_unavailable_js_error)?
    } else {
        OpfsOwner::acquire(&identity).await.map_err(err_js)?
    };
    let owner = match storage_grant {
        Some(grant) => await_storage_grant(owner, grant).await?,
        None => owner,
    };
    let (owner, crossing) = if recovery_wipe {
        wipe_keeping_queue(scope, owner).await?
    } else {
        (owner, Crossing::default())
    };
    let mut opened = open_storage(scope, owner, crossing).await?;
    if recovery_wipe {
        opened.outcome = CacheOpenOutcome::ResetStorageUncertain;
    }
    Ok(opened)
}

async fn open_cache_inner(
    scope: String,
    hot_capacity: Option<u32>,
    recovery_wipe: bool,
    storage_grant: Option<js_sys::Function>,
    if_available: bool,
) -> Result<(CacheEngine, CacheOpenOutcome, QueueReport, JsSchemaChange), JsValue> {
    validate_hot_capacity(hot_capacity)?;
    let schema = runtime_schema()?;
    let opened =
        acquire_storage(&scope, recovery_wipe, storage_grant.as_ref(), if_available).await?;
    let Adopted {
        engine,
        sidecar,
        outcome,
        queue,
        change,
    } = adopted_engine(&scope, opened, hot_capacity, schema).await?;
    Ok((
        CacheEngine {
            state: Rc::new(Mutex::new(CacheState {
                selections: RecordSelectionCache::default(),
                engine: Some(engine),
                sidecar,
                loss_to_tell: queue.lost(),
                mail_generation: soup_filter_cache_adapter::mail::new_generation(),
                scope,
                hot_capacity,
                reset_required: false,
                sync_run: None,
                prepared_write: None,
                #[cfg(test)]
                projection_reads: 0,
                #[cfg(test)]
                staged_commits: 0,
                #[cfg(test)]
                stages_kept: 0,
            })),
            ops: Rc::new(RefCell::new(OpInterner::default())),
        },
        outcome,
        queue,
        change,
    ))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsQueueReport {
    outcome: &'static str,
    kept: u64,
    dropped: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    read_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wipe_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    import_ms: Option<f64>,
}

fn cache_open_result(
    engine: CacheEngine,
    outcome: CacheOpenOutcome,
    queue: QueueReport,
    change: &JsSchemaChange,
) -> Result<JsValue, JsValue> {
    let result = js_sys::Object::new();
    js_sys::Reflect::set(
        &result,
        &JsValue::from_str("engine"),
        &JsValue::from(engine),
    )?;
    js_sys::Reflect::set(
        &result,
        &JsValue::from_str("outcome"),
        &JsValue::from_str(outcome.as_str()),
    )?;
    js_sys::Reflect::set(&result, &JsValue::from_str("schemaChange"), &to_js(change)?)?;
    js_sys::Reflect::set(
        &result,
        &JsValue::from_str("queue"),
        &to_js(&JsQueueReport {
            outcome: queue.outcome.as_str(),
            kept: queue.kept,
            dropped: queue.dropped,
            read_ms: queue.times.read_ms,
            wipe_ms: queue.times.wipe_ms,
            import_ms: queue.times.import_ms,
        })?,
    )?;
    Ok(result.into())
}

/// Opens (or creates) the cache for `scope` after acquiring its exclusive OPFS
/// owner lock. The physical identity is derived from `scope` alone; disposable
/// incomplete or incompatible files are reset and reopened before returning.
#[wasm_bindgen(js_name = openCache)]
pub async fn open_cache(scope: String, hot_capacity: Option<u32>) -> Result<CacheEngine, JsValue> {
    open_cache_inner(scope, hot_capacity, false, None, false)
        .await
        .map(|(engine, ..)| engine)
}

/// Additive open API returning the engine and payload-free recovery outcome.
///
/// When given, `on_owner_lock_acquired` is called once the owner lock is held
/// and before any OPFS access; opening continues after its promise resolves.
/// A rejection releases the lock without touching storage.
///
/// With `if_available`, opening never waits behind another holder of the
/// owner lock: it rejects at once, touching nothing, with an error whose
/// `cacheOwnerLockUnavailable` property is `true`.
///
/// When another context keeps the database files open through the adapter's
/// bounded wait, opening rejects with an error whose `cacheStorageBusy`
/// property is `true`. A plain open has then changed neither file; a recovery
/// wipe may have removed one of them.
#[wasm_bindgen(js_name = openCacheWithOutcome)]
pub async fn open_cache_with_outcome(
    scope: String,
    hot_capacity: Option<u32>,
    on_owner_lock_acquired: Option<js_sys::Function>,
    if_available: Option<bool>,
) -> Result<JsValue, JsValue> {
    let (engine, outcome, queue, change) = open_cache_inner(
        scope,
        hot_capacity,
        false,
        on_owner_lock_acquired,
        if_available.unwrap_or(false),
    )
    .await?;
    cache_open_result(engine, outcome, queue, &change)
}

/// Acquires the canonical owner once, recovery-wipes all but the mutation queue,
/// then opens a fresh cache while continuously retaining that same owner lock.
#[wasm_bindgen(js_name = openCacheForRecovery)]
pub async fn open_cache_for_recovery(
    scope: String,
    hot_capacity: Option<u32>,
) -> Result<CacheEngine, JsValue> {
    open_cache_inner(scope, hot_capacity, true, None, false)
        .await
        .map(|(engine, ..)| engine)
}

/// Additive recovery-open API returning the engine and coarse wipe outcome.
/// `on_owner_lock_acquired` and `if_available` behave as in
/// [`openCacheWithOutcome`](open_cache_with_outcome); both precede the wipe.
#[wasm_bindgen(js_name = openCacheForRecoveryWithOutcome)]
pub async fn open_cache_for_recovery_with_outcome(
    scope: String,
    hot_capacity: Option<u32>,
    on_owner_lock_acquired: Option<js_sys::Function>,
    if_available: Option<bool>,
) -> Result<JsValue, JsValue> {
    let (engine, outcome, queue, change) = open_cache_inner(
        scope,
        hot_capacity,
        true,
        on_owner_lock_acquired,
        if_available.unwrap_or(false),
    )
    .await?;
    cache_open_result(engine, outcome, queue, &change)
}

/// Physical database identity this build opens for `scope`; it also names the
/// OPFS files and derives the owner Web Lock name.
#[wasm_bindgen(js_name = cacheDatabaseIdentity)]
pub fn cache_database_identity(scope: String) -> String {
    database_identity(&scope)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaleDatabaseCleanup {
    outcome: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    queued_mutations: Option<u64>,
}

/// Deletes one of this scope's databases that an older build left behind (see
/// [`cacheDatabaseIdentity`](cache_database_identity)), unless another context
/// holds its owner lock (`in-use`) or it still queues mutations
/// (`queued-mutations`). Never waits for the lock. A file Turso cannot read,
/// or whose queue cannot be counted, is kept and rejects; the caller should
/// use a disposable worker, because such a failure can poison the
/// worker-local OPFS registry.
#[wasm_bindgen(js_name = removeStaleCacheDatabase)]
pub async fn remove_stale_cache_database(
    scope: String,
    identity: String,
) -> Result<JsValue, JsValue> {
    if !is_stale_identity(&scope, &identity) {
        return Err(err_js("not a stale cache database for this scope"));
    }
    let Some(owner) = OpfsOwner::try_acquire(&identity).await.map_err(err_js)? else {
        return to_js(&StaleDatabaseCleanup {
            outcome: "in-use",
            queued_mutations: None,
        });
    };
    // Opening creates files where only the side file is left.
    match salvage::pending(&owner).await {
        Ok(0) => {}
        Ok(queued) => {
            owner.release().await.map_err(err_js)?;
            return to_js(&StaleDatabaseCleanup {
                outcome: "queued-mutations",
                queued_mutations: Some(queued),
            });
        }
        Err(error) => {
            owner.release().await.map_err(err_js)?;
            return Err(err_js(error));
        }
    }
    let owner = match open_owner(owner).await? {
        OpenResult::Ready(session) => {
            let connected = session.connect().map_err(err_js)?;
            let counted = count_queued_mutations(&connected);
            let owner = connected
                .try_close()
                .map_err(err_js)?
                .preserve()
                .map_err(err_js)?;
            match counted {
                Ok(QueuedMutationCount::Queued(queued)) if queued > 0 => {
                    owner.release().await.map_err(err_js)?;
                    return to_js(&StaleDatabaseCleanup {
                        outcome: "queued-mutations",
                        queued_mutations: Some(queued),
                    });
                }
                // A queue that cannot be counted may still hold work, so the
                // file is kept and the cleanup rejects as for an unreadable file.
                Err(error) => {
                    owner.release().await.map_err(err_js)?;
                    return Err(err_js(error));
                }
                // An empty queue or no queue holds no work any build could send.
                Ok(_) => owner,
            }
        }
        // Only one of the pair exists, so it never held a complete database.
        OpenResult::ResetRequired(session) => session.reset().await.map_err(err_js)?,
    };
    owner.remove_and_release().await.map_err(err_js)?;
    to_js(&StaleDatabaseCleanup {
        outcome: "removed",
        queued_mutations: None,
    })
}

/// Recovery-wipes and recreates the cache database for `scope` while holding
/// the same exclusive OPFS owner lock used by [`openCache`](open_cache).
#[wasm_bindgen(js_name = destroyCache)]
pub async fn destroy_cache(scope: String) -> Result<(), JsValue> {
    let owner = OpfsOwner::acquire(&database_identity(&scope))
        .await
        .map_err(err_js)?;
    // First, and only then: the copy of a queue that settled is inert beside
    // the database that held it, and would come back without it.
    if let Err(error) = salvage::forget(&owner.sidecar()).await {
        owner.release().await.map_err(err_js)?;
        return Err(error);
    }
    let owner = owner.recovery_wipe().await.map_err(err_js)?;
    owner.release().await.map_err(err_js)
}

#[cfg(feature = "browser-test-hooks")]
enum BrowserTestStorageMutation {
    IncompatibleNamespace,
    CorruptQueuePayload,
}

#[cfg(feature = "browser-test-hooks")]
async fn browser_test_mutate_closed_storage(
    scope: String,
    mutation: BrowserTestStorageMutation,
) -> Result<(), JsValue> {
    let owner = OpfsOwner::acquire(&database_identity(&scope))
        .await
        .map_err(err_js)?;
    let session = match open_owner(owner).await? {
        OpenResult::Ready(session) => session,
        OpenResult::ResetRequired(session) => {
            let owner = session.reset().await.map_err(err_js)?;
            owner.release().await.map_err(err_js)?;
            return Err(err_js("browser-test storage was already reset-required"));
        }
    };
    let connected = session.connect().map_err(err_js)?;
    let mut storage = match TursoStorage::from_opfs_session(connected, &scope) {
        Ok(storage) => storage,
        Err(failure) => {
            let owner = failure.reset().await.map_err(err_js)?;
            owner.release().await.map_err(err_js)?;
            return Err(err_js("browser-test storage validation failed"));
        }
    };
    match mutation {
        BrowserTestStorageMutation::IncompatibleNamespace => {
            storage.browser_test_make_namespace_incompatible()
        }
        BrowserTestStorageMutation::CorruptQueuePayload => {
            storage.browser_test_corrupt_queue_payload()
        }
    }
    .map_err(err_js)?;
    match storage.try_close().map_err(err_js)? {
        TursoStorageCloseOutcome::Healthy(closed) => closed
            .preserve()
            .map_err(err_js)?
            .release()
            .await
            .map_err(err_js),
        TursoStorageCloseOutcome::ResetRequired(closed) => {
            let owner = closed.reset().await.map_err(err_js)?;
            owner.release().await.map_err(err_js)?;
            Err(err_js("browser-test mutation unexpectedly required reset"))
        }
    }
}

/// Test-artifact-only incompatible-namespace hook.
#[cfg(feature = "browser-test-hooks")]
#[wasm_bindgen(js_name = browserTestMakeNamespaceIncompatible)]
pub async fn browser_test_make_namespace_incompatible(scope: String) -> Result<(), JsValue> {
    browser_test_mutate_closed_storage(scope, BrowserTestStorageMutation::IncompatibleNamespace)
        .await
}

/// Test-artifact-only corrupt-queue hook.
#[cfg(feature = "browser-test-hooks")]
#[wasm_bindgen(js_name = browserTestCorruptQueuePayload)]
pub async fn browser_test_corrupt_queue_payload(scope: String) -> Result<(), JsValue> {
    browser_test_mutate_closed_storage(scope, BrowserTestStorageMutation::CorruptQueuePayload).await
}

/// Schema hash baked into this build (build diagnostics).
#[wasm_bindgen(js_name = schemaHash)]
pub fn schema_hash() -> String {
    cache_core::meta::SCHEMA_HASH.to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CacheBuildInfo {
    package_version: &'static str,
    schema_hash: &'static str,
    schema_compatibility_epoch: u32,
    format_version: u32,
    storage_schema_version: u32,
}

/// Read-only metadata embedded in this WASM binary, available without opening storage.
/// Recovery fixtures compare both artifacts before invoking any destructive hook.
#[wasm_bindgen(js_name = cacheBuildInfo)]
pub fn cache_build_info() -> Result<JsValue, JsValue> {
    to_js(&CacheBuildInfo {
        package_version: env!("CARGO_PKG_VERSION"),
        schema_hash: cache_core::meta::SCHEMA_HASH,
        schema_compatibility_epoch: cache_core::codec::CACHE_SCHEMA_COMPATIBILITY_EPOCH,
        format_version: cache_core::codec::CACHE_FORMAT_VERSION,
        storage_schema_version: cache_turso::STORAGE_SCHEMA_VERSION,
    })
}

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Read envelopes contain strings and JSON values. Converting the JSON in one
/// call avoids a Wasm/JS crossing for every nested field and array element.
fn read_response_to_js<'a, T: Serialize>(
    response: &T,
    values: impl IntoIterator<Item = &'a serde_json::Value>,
) -> Result<JsValue, JsValue> {
    // Preserve the existing rejection of integer values outside JS's safe
    // range. JSON.parse would otherwise silently round them. Floating-point
    // values already have JS Number semantics and are allowed at any magnitude.
    if values.into_iter().any(has_unsafe_json_integer) {
        return to_js(response);
    }
    let json = serde_json::to_string(response).map_err(err_js)?;
    js_sys::JSON::parse(&json)
}

/// JSON values a watch update sends to JS. Patch values cross the boundary
/// the same way as a hit's data, so they need the same integer check.
fn query_update_values(
    update: &cache_core::engine::watch_query::QueryUpdate,
) -> Vec<&serde_json::Value> {
    use cache_core::engine::watch_query::QueryUpdate;
    match update {
        QueryUpdate::Hit { data, .. } => vec![data.as_ref()],
        QueryUpdate::Patch { patches, .. } => patches.iter().map(|patch| &patch.value).collect(),
        QueryUpdate::Miss { .. } => Vec::new(),
    }
}

fn has_unsafe_json_integer(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Number(number) => is_unsafe_integer(number),
        serde_json::Value::Array(values) => values.iter().any(has_unsafe_json_integer),
        serde_json::Value::Object(values) => values.values().any(has_unsafe_json_integer),
        _ => false,
    }
}

/// An integer outside JS's safe range.
fn is_unsafe_integer(number: &serde_json::Number) -> bool {
    const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;
    !number.is_f64()
        && number
            .as_i64()
            .is_none_or(|n| !(-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&n))
}

/// A JSON value from JS, as `serde_wasm_bindgen` reads it: written by the
/// host's `JSON.stringify` and parsed here once, which avoids a Wasm/JS
/// crossing for every nested field and array element. A value that
/// `JSON.stringify` cannot write, or whose text does not parse back (a lone
/// surrogate), is read the old way. Both read numbers as the JS value they
/// are, so an integer past the safe range becomes a float here too. A
/// property whose value is `undefined`, which `JSON.parse` never produces,
/// is left out where the old way read it as null.
fn json_value_from_js(value: JsValue) -> Result<serde_json::Value, JsValue> {
    if let Some(text) = js_sys::JSON::stringify(&value)
        .ok()
        .and_then(|text| text.as_string())
        && let Ok(mut parsed) = serde_json::from_str(&text)
    {
        unsafe_integers_to_floats(&mut parsed);
        return Ok(parsed);
    }
    serde_wasm_bindgen::from_value(value).map_err(err_js)
}

fn unsafe_integers_to_floats(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Number(number) if is_unsafe_integer(number) => {
            if let Some(float) = number.as_f64().and_then(serde_json::Number::from_f64) {
                *number = float;
            }
        }
        serde_json::Value::Array(values) => values.iter_mut().for_each(unsafe_integers_to_floats),
        serde_json::Value::Object(values) => {
            values.values_mut().for_each(unsafe_integers_to_floats)
        }
        _ => {}
    }
}

const RESET_REQUIRED_MARKER: &str = "cacheStorageResetRequired";
const RESET_REQUIRED_MESSAGE: &str = "cache storage reset required";
const OWNER_LOCK_UNAVAILABLE_MARKER: &str = "cacheOwnerLockUnavailable";
const STORAGE_BUSY_MARKER: &str = "cacheStorageBusy";
const OWNER_LOCK_UNAVAILABLE_MESSAGE: &str = "cache database owner lock is held by another context";

/// A `writeQuery` or `prepareWrite` request: the response, and the
/// operations its `context` names, interned.
fn query_write_request(
    ops: &RefCell<OpInterner>,
    context: JsValue,
    query: String,
    operation_name: Option<String>,
    variables: JsValue,
    data: JsValue,
    identity: Option<String>,
) -> Result<(NetworkRequest, PreparedKind), JsValue> {
    let context: JsWriteContext = serde_wasm_bindgen::from_value(context).map_err(err_js)?;
    let request = NetworkRequest {
        query,
        operation_name,
        variables: parse_variables(variables)?,
        data: serde_wasm_bindgen::from_value(data).map_err(err_js)?,
        identity,
        scope: None,
    };
    let origin = context
        .origin_op_id
        .map(|name| ops.borrow_mut().intern(&name));
    let registration = context.registration.map(|registration| {
        let op_id = ops.borrow_mut().intern(&registration.op_id);
        (op_id, registration.entity_resolvers)
    });
    Ok((
        request,
        PreparedKind::Query {
            origin,
            registration,
        },
    ))
}

/// A write's response as its projection passes read it, with the records
/// the engine normalized when there are any.
fn write_response<'a>(
    schema: &'a cache_core::meta::Schema,
    request: &'a NetworkRequest,
    normalized: Option<&'a NormalizedResponse>,
) -> WriteResponse<'a> {
    match normalized {
        Some(normalized) => WriteResponse::with_updates(
            schema,
            &request.query,
            request.operation_name.as_deref(),
            &request.variables,
            &request.data,
            normalized.updates(),
        ),
        None => WriteResponse::new(
            schema,
            &request.query,
            request.operation_name.as_deref(),
            &request.variables,
            &request.data,
        ),
    }
}

/// All rejections surface as real `Error` objects with consistent
/// `instanceof Error` and `.message` behavior.
fn err_js(error: impl std::fmt::Display) -> JsValue {
    js_sys::Error::new(&error.to_string()).into()
}

fn closed_js_error() -> JsValue {
    err_js("cache engine is closed")
}

fn reset_required_js_error() -> JsValue {
    let error = js_sys::Error::new(RESET_REQUIRED_MESSAGE);
    js_sys::Reflect::set(
        error.as_ref(),
        &JsValue::from_str(RESET_REQUIRED_MARKER),
        &JsValue::TRUE,
    )
    .expect("new JavaScript Error accepts the reset marker");
    error.into()
}

/// Converts an OPFS adapter error, marking a path another context kept open
/// for the whole busy wait with a `cacheStorageBusy` property of `true`.
fn storage_err_js(error: &OpfsError) -> JsValue {
    let value = err_js(error);
    if error.kind() == OpfsErrorKind::Busy {
        js_sys::Reflect::set(
            &value,
            &JsValue::from_str(STORAGE_BUSY_MARKER),
            &JsValue::TRUE,
        )
        .expect("new JavaScript Error accepts the busy marker");
    }
    value
}

fn owner_lock_unavailable_js_error() -> JsValue {
    let error = js_sys::Error::new(OWNER_LOCK_UNAVAILABLE_MESSAGE);
    js_sys::Reflect::set(
        error.as_ref(),
        &JsValue::from_str(OWNER_LOCK_UNAVAILABLE_MARKER),
        &JsValue::TRUE,
    )
    .expect("new JavaScript Error accepts the unavailable marker");
    error.into()
}

fn engine_error_requires_reset(error: &EngineError<TursoStorageError>) -> bool {
    matches!(
        error,
        EngineError::Storage(storage_error) if storage_error.requires_physical_reset()
    )
}

fn parse_variables(
    variables: JsValue,
) -> Result<serde_json::Map<String, serde_json::Value>, JsValue> {
    if variables.is_undefined() || variables.is_null() {
        return Ok(serde_json::Map::new());
    }
    serde_wasm_bindgen::from_value(variables).map_err(err_js)
}

fn parse_vec<T: serde::de::DeserializeOwned>(value: JsValue) -> Result<Vec<T>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(Vec::new());
    }
    serde_wasm_bindgen::from_value(value).map_err(err_js)
}

fn parse_query_inspection(
    query: String,
    operation_name: Option<String>,
    path: JsValue,
    variable_filters: Vec<serde_json::Map<String, serde_json::Value>>,
) -> Result<QueryInspection, JsValue> {
    let path: Vec<JsInspectionPathSegment> =
        serde_wasm_bindgen::from_value(path).map_err(err_js)?;
    Ok(QueryInspection {
        query,
        operation_name,
        path: path.into_iter().map(|segment| segment.field).collect(),
        variable_filters,
    })
}

/// Closes `storage`, then wipes it but for its queue if its health is uncertain.
async fn close_storage(
    scope: &str,
    storage: BrowserStorage,
    reset_required: bool,
) -> Result<OpfsOwner, JsValue> {
    let (owner, healthy) = match unwrap_storage(storage).try_close().map_err(err_js)? {
        TursoStorageCloseOutcome::Healthy(closed) => (closed.preserve(), !reset_required),
        TursoStorageCloseOutcome::ResetRequired(closed) => (closed.preserve_for_wipe(), false),
    };
    let owner = owner.map_err(err_js)?;
    if healthy {
        return Ok(owner);
    }
    wipe_keeping_queue(scope, owner)
        .await
        .map(|(owner, _)| owner)
}

/// Closes `storage`, then wipes it and everything it queued.
async fn discard_storage(storage: BrowserStorage, sidecar: &Sidecar) -> Result<OpfsOwner, JsValue> {
    let storage = unwrap_storage(storage);
    // As in `destroy_cache`.
    if let Err(error) = salvage::forget(sidecar).await {
        release_storage(storage).await?;
        return Err(error);
    }
    match storage.try_close().map_err(err_js)? {
        TursoStorageCloseOutcome::Healthy(closed) => closed.reset().await,
        TursoStorageCloseOutcome::ResetRequired(closed) => closed.reset().await,
    }
    .map_err(err_js)
}

#[wasm_bindgen]
impl CacheEngine {
    /// Returns payload-free durable mutation queue diagnostics.
    #[wasm_bindgen(js_name = queueDiagnostics)]
    pub fn queue_diagnostics(&self) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            // Observation failures bypass `engine_result`: diagnostics never
            // latch reset-required state or alter the engine lifecycle.
            let diagnostics = state
                .engine_mut()?
                .queue_diagnostics()
                .await
                .map_err(err_js)?;
            let value = js_sys::Object::new();
            let available = diagnostics.availability == QueueDiagnosticsAvailability::Available;
            js_sys::Reflect::set(
                &value,
                &JsValue::from_str("availability"),
                &JsValue::from_str(if available {
                    "available"
                } else {
                    "unavailable"
                }),
            )?;
            js_sys::Reflect::set(
                &value,
                &JsValue::from_str("depth"),
                &if available {
                    JsValue::from_str(&diagnostics.depth.to_string())
                } else {
                    JsValue::NULL
                },
            )?;
            js_sys::Reflect::set(
                &value,
                &JsValue::from_str("oldestCreatedAtMs"),
                &if available {
                    diagnostics
                        .oldest_created_at_ms
                        .map_or(JsValue::NULL, |timestamp| {
                            JsValue::from_str(&timestamp.to_string())
                        })
                } else {
                    JsValue::NULL
                },
            )?;
            Ok(value.into())
        })
    }

    /// Copies the WAL into the database file once it holds 500 frames or more.
    /// The worker calls it between requests, when its queue is empty, so a
    /// COMMIT rarely reaches the 1,000 frames at which Turso copies inside it.
    /// Resolves to `{ran, walFrames, backfilledFrames}`. A failed copy rejects
    /// and leaves the WAL whole for the next call to retry; like any storage
    /// call, only an error that means corruption latches a reset.
    #[wasm_bindgen(js_name = checkpointIfDue)]
    pub fn checkpoint_if_due(&self) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            let result = turso_storage(state.engine_mut()?.storage()).checkpoint_if_due();
            let checkpoint = state.engine_result(result.map_err(EngineError::Storage))?;
            to_js(&JsWalCheckpoint {
                ran: checkpoint.ran,
                wal_frames: checkpoint.wal_frames,
                backfilled_frames: checkpoint.backfilled_frames,
            })
        })
    }

    /// Writes the next batch of the Mail attachment facts a cache stored before
    /// it had them, in a transaction of its own. The worker calls it between
    /// requests, when its queue is empty, until it resolves `done`; until then,
    /// and while a shadow composed before them is left, the lists that read
    /// the facts are answered from the server. Resolves to
    /// `{documents, done, ran}`, where `ran` is false for a cache that already
    /// had its facts, for which no batch ran; a failed batch rejects, writes
    /// nothing, and the next call tries it again.
    #[wasm_bindgen(js_name = writeAttachmentFacts)]
    pub fn write_attachment_facts(&self) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            let storage = turso_storage(state.engine_mut()?.storage());
            let ran = storage.attachment_facts_pending();
            let result = storage.write_attachment_facts();
            let step = state.engine_result(result.map_err(EngineError::Storage))?;
            to_js(&JsAttachmentFactsStep {
                documents: step.documents,
                done: step.done,
                ran,
            })
        })
    }

    /// Flushes the WAL when a COMMIT appended to it since the last flush, so
    /// every write so far survives an OS crash or power loss. Cache COMMITs
    /// do not flush; the worker calls this once writes go quiet and before it
    /// lets the database go. Resolves to whether it flushed.
    #[wasm_bindgen(js_name = flushWal)]
    pub fn flush_wal(&self) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            let result = turso_storage(state.engine_mut()?.storage()).flush_wal();
            let flushed = state.engine_result(result.map_err(EngineError::Storage))?;
            Ok(JsValue::from_bool(flushed))
        })
    }

    /// Returns the current in-memory cache revision as an unsigned decimal string.
    #[wasm_bindgen(js_name = currentRevision)]
    pub fn current_revision(&self) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            let revision = state.engine_mut()?.current_revision();
            Ok(JsValue::from_str(&revision.to_string()))
        })
    }

    /// Returns the durable cache generation, initializing it when absent.
    #[wasm_bindgen(js_name = currentStorageGeneration)]
    pub fn current_storage_generation(&self) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            let result = state.engine_mut()?.current_storage_generation().await;
            let generation = state.engine_result(result)?;
            Ok(JsValue::from_str(&generation.to_string()))
        })
    }

    /// Returns the opaque identity bound to this cache, or `null` when no
    /// identity-bearing response has been stored yet.
    #[wasm_bindgen(js_name = boundIdentity)]
    pub fn bound_identity(&self) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            let result = state.engine_mut()?.current_identity().await;
            let identity = state.engine_result(result)?;
            to_js(&identity)
        })
    }

    /// Attempts a cache read. Resolves to `{kind:"hit",data}` or
    /// `{kind:"miss"}`. When `opId` is given, the operation is registered
    /// as active for dependency-driven re-execution.
    #[wasm_bindgen(js_name = readQuery)]
    pub fn read_query(
        &self,
        op_id: Option<String>,
        query: String,
        operation_name: Option<String>,
        variables: JsValue,
        entity_resolvers: JsValue,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let vars = parse_variables(variables)?;
            let entity_resolvers: Vec<EntityResolver> = parse_vec(entity_resolvers)?;
            let op = op_id.map(|name| ops.borrow_mut().intern(&name));
            let result = state
                .engine_mut()?
                .read_query_with_entity_resolvers(
                    op,
                    &query,
                    operation_name.as_deref(),
                    &vars,
                    &entity_resolvers,
                )
                .await;
            let result = state.engine_result(result)?;
            let response = match result {
                ReadResult::Hit { data } => JsReadResult::Hit { data },
                ReadResult::Miss => JsReadResult::Miss,
            };
            let data = match &response {
                JsReadResult::Hit { data } => Some(data),
                JsReadResult::Miss => None,
            };
            read_response_to_js(&response, data)
        })
    }

    /// Incrementally projects an ordinary query at one engine revision.
    #[wasm_bindgen(js_name = watchQuery)]
    pub fn watch_query(
        &self,
        op_id: String,
        query: String,
        operation_name: Option<String>,
        variables: JsValue,
        entity_resolvers: JsValue,
        since: Option<String>,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let variables = parse_variables(variables)?;
            let entity_resolvers: Vec<EntityResolver> = parse_vec(entity_resolvers)?;
            let since = since
                .map(|value| value.parse())
                .transpose()
                .map_err(err_js)?;
            let op = ops.borrow_mut().intern(&op_id);
            let result = state
                .engine_mut()?
                .watch_query(
                    op,
                    &query,
                    operation_name.as_deref(),
                    &variables,
                    &entity_resolvers,
                    since,
                )
                .await;
            let result = state.engine_result(result)?;
            read_response_to_js(&result, query_update_values(&result))
        })
    }

    /// Projects explicit normalized entity keys through a named GraphQL
    /// fragment without scanning storage.
    #[wasm_bindgen(js_name = readRecordsByKeys)]
    pub fn read_records_by_keys(
        &self,
        document: String,
        fragment_name: String,
        keys: JsValue,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let schema = state.engine_mut()?.schema_snapshot();
            let selection = state
                .selections
                .get(&schema, document, fragment_name)
                .map_err(err_js)?;
            let keys: Vec<String> = parse_vec(keys)?;
            let keys: Vec<_> = keys.into_iter().map(|key| EntityKey(key.into())).collect();
            let result = state
                .engine_mut()?
                .read_records_by_keys(&selection, &keys)
                .await;
            let records = state.engine_result(result)?;
            let response = JsRecordSelectionResult {
                revision: records.revision.to_string(),
                records: records.value,
            };
            read_response_to_js(
                &response,
                response.records.iter().map(|record| &record.record),
            )
        })
    }

    /// Searches the compact materialized projection. Empty queries use the
    /// indexed recent path; text queries rank streamed compact matches without
    /// scanning normalized record blobs.
    pub fn search(&self, request: JsValue) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let request: SearchRequest = serde_wasm_bindgen::from_value(request).map_err(err_js)?;
            let result = state.engine_mut()?.search(&request).await;
            let page = state.engine_result(result)?;
            to_js(&page)
        })
    }

    /// Evaluates one exact current-profile GraphQL Soup filter request.
    #[wasm_bindgen(js_name = entityFilter)]
    pub fn entity_filter(&self, request: JsValue) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let request: JsEntityFilterRequest =
                serde_wasm_bindgen::from_value(request).map_err(err_js)?;
            if let Some(live) = &request.live_query {
                if live.release {
                    state.engine_mut()?.release_live_query(&live.id);
                    return to_js(&JsEntityFilterResult::Unsupported);
                }
                if request.mail.is_some() || request.baseline.is_none() {
                    return Err(err_js(
                        "live queries require a reconciled baseline and do not accept mail cursors",
                    ));
                }
            }
            if request.property_sort.is_some() && request.mail.is_some() {
                return Err(err_js("a property sort cannot page cached Mail"));
            }
            if let Some(mail) = request.mail {
                let baseline = request
                    .baseline
                    .unwrap_or_default()
                    .into_iter()
                    .map(|entry| {
                        soup_filter_cache_adapter::reconciliation_baseline_entry(
                            entry.key,
                            &entry.sort_timestamp,
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(err_js)?;
                let generation = state.mail_generation.clone();
                let result = soup_filter_cache_adapter::mail::page_current(
                    state.engine_mut()?,
                    &generation,
                    request.filters,
                    &request.sort_method,
                    &request.sort_direction,
                    request.limit,
                    mail,
                    &baseline,
                )
                .await
                .map_err(|error| match error {
                    soup_filter_cache_adapter::mail::PageError::Engine(error) => {
                        state.engine_error(error)
                    }
                    soup_filter_cache_adapter::mail::PageError::Adapter(error) => err_js(error),
                })?;
                return to_js(&result);
            }
            let outcome = match &request.property_sort {
                Some(sort) => {
                    if request.sort_method != "PROPERTY" {
                        return Err(err_js("a property sort needs the PROPERTY sort method"));
                    }
                    soup_filter_cache_adapter::property_sort::compile_current_property_sort_request(
                        state.engine_mut()?.storage(),
                        request.filters,
                        &request.sort_direction,
                        request.limit,
                        sort,
                    )
                }
                None => compile_filter_request(
                    request.filters,
                    &request.sort_method,
                    &request.sort_direction,
                    request.limit,
                ),
            }
            .map_err(err_js)?;
            // A date sort is ordered here only once every matching document
            // has current date facts; otherwise the server orders it. One
            // that reads the sort index checks that in one probe while every
            // task's facts are current.
            // A plan a request that read nothing left behind is not this one's.
            state.sort_plan(false)?;
            let index_ready = match request.property_sort.as_ref().and_then(
                soup_filter_cache_adapter::property_sort::PropertySort::indexed_date_definition,
            ) {
                Some(definition) => {
                    let ready =
                        turso_storage(state.engine_mut()?.storage()).sort_index_ready(definition);
                    state.engine_result(ready.map_err(EngineError::Storage))?
                }
                None => false,
            };
            let outcome = match (&request.property_sort, outcome) {
                (Some(_), SoupFilterCompileOutcome::Supported(query)) if index_ready => {
                    SoupFilterCompileOutcome::Supported(query)
                }
                (Some(sort), SoupFilterCompileOutcome::Supported(query)) => {
                    match soup_filter_cache_adapter::property_sort::property_sort_fence_query(
                        &query, sort,
                    )
                    .map_err(err_js)?
                    {
                        Some(fence) => {
                            let fenced = state
                                .engine_mut()?
                                .reconcile_predicate_index(&fence, &[])
                                .await;
                            let fenced = state.engine_result(fenced)?;
                            if soup_filter_cache_adapter::property_sort::property_sort_fence_clear(
                                &fenced.value,
                            ) {
                                SoupFilterCompileOutcome::Supported(query)
                            } else {
                                SoupFilterCompileOutcome::Unsupported
                            }
                        }
                        None => SoupFilterCompileOutcome::Supported(query),
                    }
                }
                (_, outcome) => outcome,
            };
            let property_sort = request.property_sort.is_some();
            let result = match outcome {
                SoupFilterCompileOutcome::Unsupported => JsEntityFilterResult::Unsupported,
                SoupFilterCompileOutcome::Supported(query) if request.baseline.is_some() => {
                    let baseline = request.baseline.unwrap();
                    if baseline.len()
                        > cache_core::predicate::reconciliation::MAX_RECONCILIATION_BASELINE
                    {
                        return Err(err_js("reconciliation baseline is too large"));
                    }
                    let baseline = baseline
                        .into_iter()
                        .map(|entry| entry.into_entry(property_sort, &request.sort_direction))
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(err_js)?;
                    if let Some(live) = request.live_query {
                        let schema = state.engine_mut()?.schema_snapshot();
                        let selection = state
                            .selections
                            .get(&schema, live.document, live.fragment_name)
                            .map_err(err_js)?;
                        let since = live
                            .since
                            .map(|revision| revision.parse::<cache_core::revision::CacheRevision>())
                            .transpose()
                            .map_err(err_js)?;
                        let row =
                            soup_filter_cache_adapter::channel_list_row::live_row_shape(live.row);
                        let result = state
                            .engine_mut()?
                            .read_live_query(
                                &live.id,
                                cache_core::engine::live_query::LiveQuerySpec {
                                    query,
                                    baseline,
                                    selection,
                                    row,
                                },
                                since,
                            )
                            .await;
                        let update = state.engine_result(result)?;
                        let sort_plan = state.sort_plan(property_sort)?;
                        return to_js(&JsEntityFilterResult::LiveQuery { update, sort_plan });
                    }
                    let result = state
                        .engine_mut()?
                        .reconcile_predicate_index(&query, &baseline)
                        .await;
                    let result = state.engine_result(result)?;
                    let sort_plan = state.sort_plan(property_sort)?;
                    JsEntityFilterResult::Reconciled {
                        sort_plan,
                        revision: result.revision.to_string(),
                        keys: result
                            .value
                            .keys
                            .into_iter()
                            .map(|key| key.as_str().to_owned())
                            .collect(),
                        retained_keys: result
                            .value
                            .retained_keys
                            .into_iter()
                            .map(|key| key.as_str().to_owned())
                            .collect(),
                        optimistic: result.value.optimistic,
                    }
                }
                SoupFilterCompileOutcome::Supported(query) => {
                    let result = state.engine_mut()?.query_predicate_index(&query).await;
                    let result = state.engine_result(result)?;
                    let sort_plan = state.sort_plan(property_sort)?;
                    let revision = result.revision.to_string();
                    match result.value {
                        PredicateQueryResult::Complete(keys) => JsEntityFilterResult::Complete {
                            revision,
                            keys: keys
                                .into_iter()
                                .map(|key| key.as_str().to_owned())
                                .collect(),
                            optimistic: false,
                            sort_plan,
                        },
                        PredicateQueryResult::Optimistic(keys) => JsEntityFilterResult::Complete {
                            revision,
                            keys: keys
                                .into_iter()
                                .map(|key| key.as_str().to_owned())
                                .collect(),
                            optimistic: true,
                            sort_plan,
                        },
                        PredicateQueryResult::Incomplete => {
                            JsEntityFilterResult::Incomplete { revision }
                        }
                    }
                }
            };
            to_js(&result)
        })
    }

    /// Normalizes and stores a network response. Resolves to
    /// `{changed: string[], affectedOps: string[], reset: boolean}` —
    /// `affectedOps` are the registered operation ids (excluding
    /// `originOpId`) whose data changed. `identity` is an opaque session tag
    /// (extracted by the exchange from the response); a tag mismatching the
    /// cache's bound identity wipes and rebinds atomically with this write.
    #[wasm_bindgen(js_name = writeQuery)]
    pub fn write_query(
        &self,
        context: JsValue,
        query: String,
        operation_name: Option<String>,
        variables: JsValue,
        data: JsValue,
        identity: Option<String>,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let (request, kind) = query_write_request(
                &ops,
                context,
                query,
                operation_name,
                variables,
                data,
                identity,
            )?;
            let prepared = state.prepare_query_write(request, kind).await?;
            to_js(&state.commit_query_write(prepared, &ops).await?)
        })
    }

    /// The first half of `writeQuery`, as `prepareHydrate` is of
    /// `hydrateQuery`: converts the response for the registration in
    /// `context` and reads the projection rows it sets itself, without
    /// writing. The engine keeps it for `stepWrite`, `stageWrite` and
    /// `commitWrite`, replacing any write it kept before. Between them the
    /// host may run requests that only read; whatever runs, the commit
    /// writes the response as `writeQuery` would at that moment.
    #[wasm_bindgen(js_name = prepareWrite)]
    pub fn prepare_write(
        &self,
        context: JsValue,
        query: String,
        operation_name: Option<String>,
        variables: JsValue,
        data: JsValue,
        identity: Option<String>,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.prepared_write = None;
            state.ensure_callable()?;
            let (request, kind) = query_write_request(
                &ops,
                context,
                query,
                operation_name,
                variables,
                data,
                identity,
            )?;
            let prepared = state.prepare_query_write(request, kind).await?;
            state.prepared_write = Some(prepared);
            Ok(JsValue::UNDEFINED)
        })
    }

    /// Writes the query write `prepareWrite` kept and resolves like
    /// `writeQuery` issued now.
    #[wasm_bindgen(js_name = commitWrite)]
    pub fn commit_write(&self) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            let prepared = state
                .prepared_write
                .take()
                .ok_or_else(|| err_js("no prepared write to commit"))?;
            to_js(&state.commit_query_write(prepared, &ops).await?)
        })
    }

    /// Normalizes and stores a query response while returning only fields not
    /// marked `@cacheOnly` in the GraphQL document.
    #[wasm_bindgen(js_name = hydrateQuery)]
    pub fn hydrate_query(
        &self,
        query: String,
        operation_name: Option<String>,
        variables: JsValue,
        data: JsValue,
        identity: Option<String>,
        hydration_scope: JsValue,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let request = NetworkRequest::parse(query, operation_name, variables, data, identity)?;
            let prepared = state.prepare_hydrate(request, hydration_scope).await?;
            to_js(&state.commit_hydrate(prepared, &ops).await?)
        })
    }

    /// The first half of `hydrateQuery`: converts the response and reads the
    /// projection rows it sets itself, without writing. The engine keeps the
    /// result for `stepWrite`, `stageWrite` and `commitHydrate`, replacing
    /// any write it kept before. Between them the host may run requests
    /// that only read. Whatever runs between, the commit writes the response
    /// as `hydrateQuery` would at that moment: after a write, a clear, a
    /// reset or an authority transition it reads the projections again
    /// first. A close drops the kept hydrate.
    #[wasm_bindgen(js_name = prepareHydrate)]
    pub fn prepare_hydrate(
        &self,
        query: String,
        operation_name: Option<String>,
        variables: JsValue,
        data: JsValue,
        identity: Option<String>,
        hydration_scope: JsValue,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.prepared_write = None;
            state.ensure_callable()?;
            let request = NetworkRequest::parse(query, operation_name, variables, data, identity)?;
            let prepared = state.prepare_hydrate(request, hydration_scope).await?;
            state.prepared_write = Some(prepared);
            Ok(JsValue::UNDEFINED)
        })
    }

    /// Optional, after `prepareHydrate` or `prepareWrite`: runs the kept
    /// write's next projection pass, without writing, and resolves whether
    /// one ran. The host may run requests that only read after each. It
    /// resolves false once every pass ran, or once a write since the prepare
    /// means the commit reads them again; `stageWrite` and the commit run
    /// any passes left. Rejects, keeping nothing to commit, when a pass
    /// fails: the write fails with the error it would have met whole.
    #[wasm_bindgen(js_name = stepWrite)]
    pub fn step_write(&self) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            let mut prepared = state
                .prepared_write
                .take()
                .ok_or_else(|| err_js("no prepared write to step"))?;
            state.ensure_callable()?;
            let ran = state.step_write(&mut prepared).await?;
            state.prepared_write = Some(prepared);
            Ok(JsValue::from_bool(ran))
        })
    }

    /// Optional, between the prepare and the commit: reads what the kept
    /// write merges into and computes it, without writing, so the commit
    /// only writes. The host may run requests that only read before and
    /// after it. A write since the prepare leaves nothing staged, and a
    /// staged write the commit can't use (anything changed since) is
    /// dropped: the commit then writes whole, as it always did. Rejects,
    /// keeping nothing to commit, when staging fails: the write fails with
    /// the error it would have met whole.
    #[wasm_bindgen(js_name = stageWrite)]
    pub fn stage_write(&self) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            let mut prepared = state
                .prepared_write
                .take()
                .ok_or_else(|| err_js("no prepared write to stage"))?;
            state.ensure_callable()?;
            state.stage_write(&mut prepared).await?;
            state.prepared_write = Some(prepared);
            Ok(JsValue::UNDEFINED)
        })
    }

    /// Writes the hydrate `prepareHydrate` kept and resolves like
    /// `hydrateQuery` issued now. When storage may have changed since the
    /// prepare, it reads the projections again first and the result says
    /// `projectionsReread`.
    #[wasm_bindgen(js_name = commitHydrate)]
    pub fn commit_hydrate(&self) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            let prepared = state
                .prepared_write
                .take()
                .ok_or_else(|| err_js("no prepared hydrate to commit"))?;
            to_js(&state.commit_hydrate(prepared, &ops).await?)
        })
    }

    /// Durably queues a mutation and its optimistic response, then attempts
    /// to claim the strict queue head before resolving. Claim failures are
    /// returned as a nested diagnostic outcome because enqueue succeeded.
    #[wasm_bindgen(js_name = enqueueOptimisticMutation)]
    #[allow(clippy::too_many_arguments)]
    pub fn enqueue_optimistic_mutation(
        &self,
        origin_op_id: Option<String>,
        uuid: String,
        query: String,
        operation_name: Option<String>,
        variables: JsValue,
        data: JsValue,
        link_patches: JsValue,
        revalidations: JsValue,
        identity_bindings: JsValue,
        created_at_ms: f64,
        lease_owner: String,
        now_ms: f64,
        lease_expires_at_ms: f64,
        client_metadata: JsValue,
        uncertain_calendar_event_keys: JsValue,
        generation: Option<String>,
        task_dependency_recipe: JsValue,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let vars = parse_variables(variables)?;
            let client_metadata: Option<serde_json::Value> =
                serde_wasm_bindgen::from_value(client_metadata).map_err(err_js)?;
            let data: serde_json::Value = serde_wasm_bindgen::from_value(data).map_err(err_js)?;
            let generation = Some(
                generation
                    .ok_or_else(|| err_js("missing cache response generation"))?
                    .parse::<uuid::Uuid>()
                    .map_err(err_js)?,
            );
            let client_metadata = soup_filter_cache_adapter::permissions::legacy_draft_metadata(
                client_metadata,
                &data,
                operation_name.as_deref(),
            );
            let admitted = state
                .engine_mut()?
                .snapshot_is_current(generation)
                .await
                .map_err(err_js)?;
            let empty = serde_json::json!({});
            let projection_data = if admitted { &data } else { &empty };

            let email_trash_restore = if let (true, Some(generation)) = (admitted, generation) {
                let CacheState {
                    engine, selections, ..
                } = &mut *state;
                match engine.as_mut() {
                    Some(engine) => {
                        soup_filter_cache_adapter::mail::trash_restore::capture(
                            engine,
                            selections,
                            generation,
                            &query,
                            operation_name.as_deref(),
                            &vars,
                        )
                        .await
                    }
                    None => Ok(None),
                }
            } else {
                Ok(None)
            };
            let email_trash_restore = match email_trash_restore {
                Ok(snapshot) => snapshot,
                Err(error) if engine_error_requires_reset(&error) => {
                    return Err(state.engine_error(error));
                }
                Err(_) => None,
            };

            let task_dependency_recipe: Option<cache_core::task_dependency::TaskDependencyRecipe> =
                if task_dependency_recipe.is_null() || task_dependency_recipe.is_undefined() {
                    None
                } else {
                    Some(serde_wasm_bindgen::from_value(task_dependency_recipe).map_err(err_js)?)
                };
            let link_patches: Vec<OptimisticLinkPatch> = parse_vec(link_patches)?;
            let revalidations: Vec<QueryRevalidation> = parse_vec(revalidations)?;
            let identity_bindings: Vec<cache_core::identity::IdentityBinding> =
                parse_vec(identity_bindings)?;
            let uncertain_calendar_event_keys: Vec<EntityKey<'static>> =
                parse_vec(uncertain_calendar_event_keys)?;
            let created_at_ms = parse_timestamp(created_at_ms, "enqueue timestamp")?;
            let mut projection_mutations =
                optimistic_projection_mutations(projection_data, created_at_ms);
            projection_mutations.extend(
                optimistic_notification_updates(
                    notification_projection_updates(
                        &state.engine_mut()?.schema_snapshot(),
                        state.engine_mut()?.storage(),
                        &query,
                        operation_name.as_deref(),
                        &vars,
                        projection_data,
                    )
                    .await
                    .map_err(err_js)?,
                )
                .map_err(err_js)?,
            );
            projection_mutations.extend(soup_filter_cache_adapter::mail::optimistic_updates(
                soup_filter_cache_adapter::mail::projection_updates(
                    &state.engine_mut()?.schema_snapshot(),
                    state.engine_mut()?.storage(),
                    &query,
                    operation_name.as_deref(),
                    &vars,
                    projection_data,
                )
                .await
                .map_err(|error| state.mail_projection_error(error))?,
            ));
            projection_mutations.extend(
                soup_filter_cache_adapter::mail::draft_optimistic_updates(
                    &state.engine_mut()?.schema_snapshot(),
                    state.engine_mut()?.storage(),
                    &query,
                    operation_name.as_deref(),
                    &vars,
                    projection_data,
                )
                .await
                .map_err(|error| state.mail_projection_error(error))?,
            );
            let projection_mutations = soup_filter_cache_adapter::properties::augment_optimistic(
                &state.engine_mut()?.schema_snapshot(),
                state.engine_mut()?.storage(),
                &query,
                operation_name.as_deref(),
                &vars,
                projection_data,
                projection_mutations,
            )
            .await
            .map_err(|error| state.mail_projection_error(error))?;
            let claim = MutationClaimRequest {
                owner: lease_owner,
                now_ms: parse_timestamp(now_ms, "claim timestamp")?,
                lease_expires_at_ms: parse_timestamp(
                    lease_expires_at_ms,
                    "lease expiration timestamp",
                )?,
            };
            let origin = origin_op_id.map(|name| ops.borrow_mut().intern(&name));
            let input = BeginOptimisticWrite {
                task_dependency_recipe: task_dependency_recipe.as_ref(),
                client_metadata: client_metadata.as_ref(),
                uuid: &uuid,
                query: &query,
                operation_name: operation_name.as_deref(),
                variables: &vars,
                data: &data,
                link_patches: &link_patches,
                revalidations: &revalidations,
                created_at_ms,
                identity_bindings: &identity_bindings,
            };
            let result = state
                .engine_mut()?
                .enqueue_optimistic_mutation_in_generation(
                    origin,
                    input,
                    claim,
                    cache_core::engine::authority::OptimisticEffects {
                        projections: projection_mutations,
                        uncertain_calendar_event_keys,
                    },
                    generation,
                )
                .await;
            let result = state.engine_result(result)?;
            let initial_claim = match result.initial_claim {
                InitialClaimOutcome::Claimed(claimed) => JsInitialMutationClaim::Claimed {
                    mutation: JsClaimedMutation::try_from(*claimed)?,
                },
                InitialClaimOutcome::NotRunnable => JsInitialMutationClaim::NotRunnable,
                InitialClaimOutcome::Failed(error) if engine_error_requires_reset(&error) => {
                    return Err(state.engine_error(error));
                }
                InitialClaimOutcome::Failed(error) => JsInitialMutationClaim::Failed {
                    error: error.to_string(),
                },
            };
            to_js(&JsEnqueueOptimisticMutationResult {
                // A collision's effective state can already include its Trash.
                email_trash_restore: if matches!(
                    result.upsert_kind,
                    cache_core::queue::MutationUpsertKind::Inserted
                ) {
                    email_trash_restore
                } else {
                    None
                },
                field_changes: result.write_result.field_changes,
                transaction_id: result.transaction_id.to_string(),
                upsert_kind: result.upsert_kind.into(),
                revision: result.write_result.revision.to_string(),
                revision_advanced: result.write_result.revision_advanced,
                changed: result
                    .write_result
                    .changed
                    .into_iter()
                    .map(|key| key.0.into_owned())
                    .collect(),
                affected_ops: ops.borrow().names(result.write_result.affected_ops),
                reset: result.write_result.reset,
                revalidations: result.write_result.revalidations,
                mutation_uuid: result.write_result.mutation_uuid,
                initial_claim,
            })
        })
    }

    /// Recovers cached query variables without materializing each variant.
    #[wasm_bindgen(js_name = inspectQueryVariants)]
    pub fn inspect_query_variants(
        &self,
        query: String,
        operation_name: Option<String>,
        path: JsValue,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let inspection = parse_query_inspection(query, operation_name, path, Vec::new())?;
            let result = state
                .engine_mut()?
                .inspect_query_variants(&inspection)
                .await;
            let variants = state.engine_result(result)?;
            to_js(&variants)
        })
    }

    /// Enumerates and materializes cached variants of one generated query field.
    #[wasm_bindgen(js_name = inspectQuery)]
    pub fn inspect_query(
        &self,
        query: String,
        operation_name: Option<String>,
        path: JsValue,
        variable_filters: JsValue,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let variable_filters = parse_vec(variable_filters)?;
            let inspection = parse_query_inspection(query, operation_name, path, variable_filters)?;
            let result = state.engine_mut()?.inspect_query(&inspection).await;
            let instances = state.engine_result(result)?;
            to_js(&instances)
        })
    }

    /// Inspects durable mutations without claiming them.
    #[wasm_bindgen(js_name = inspectMutations)]
    pub fn inspect_mutations(&self) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let result = soup_filter_cache_adapter::permissions::inspect_authored_mutations(
                state.engine_mut()?,
            )
            .await;
            to_js(&state.engine_result(result)?)
        })
    }

    /// Claims the oldest runnable queued mutation.
    #[wasm_bindgen(js_name = claimNextMutation)]
    pub fn claim_next_mutation(
        &self,
        owner: String,
        now_ms: f64,
        lease_expires_at_ms: f64,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let request = MutationClaimRequest {
                owner,
                now_ms: parse_timestamp(now_ms, "claim timestamp")?,
                lease_expires_at_ms: parse_timestamp(
                    lease_expires_at_ms,
                    "lease expiration timestamp",
                )?,
            };
            let result = state.engine_mut()?.claim_next_mutation(request).await;
            let claimed = state.engine_result(result)?;
            to_js(&claimed.map(JsClaimedMutation::try_from).transpose()?)
        })
    }

    /// Retains a retryable mutation and releases its queue lease.
    #[wasm_bindgen(js_name = deferOptimisticWrite)]
    pub fn defer_optimistic_write(
        &self,
        transaction_id: String,
        lease_owner: String,
        lease_generation: String,
        next_attempt_at_ms: f64,
        error: String,
        server_failure: bool,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let transaction = parse_transaction_id(&transaction_id)?;
            let claim = MutationClaimToken {
                owner: lease_owner,
                generation: parse_u64(&lease_generation, "lease generation")?,
            };
            let next_attempt_at_ms = parse_timestamp(next_attempt_at_ms, "next attempt timestamp")?;
            let result = state
                .engine_mut()?
                .defer_optimistic_write(
                    transaction,
                    claim,
                    next_attempt_at_ms,
                    error,
                    server_failure,
                )
                .await;
            let result = state.engine_result(result)?;
            let result = match result {
                DeferOptimisticWriteResult::Deferred => JsDeferOptimisticWriteResult::Deferred,
                DeferOptimisticWriteResult::DiscardedSuperseded(result) => {
                    JsDeferOptimisticWriteResult::DiscardedSuperseded {
                        replacement_transaction_id: result.replacement_transaction_id.to_string(),
                        result: js_write_result(result.write_result, &ops.borrow()),
                    }
                }
            };
            to_js(&result)
        })
    }

    /// Atomically replaces a claimed optimistic layer with the real network
    /// response and removes it from the durable queue.
    #[wasm_bindgen(js_name = commitOptimisticWrite)]
    #[allow(clippy::too_many_arguments)]
    pub fn commit_optimistic_write(
        &self,
        transaction_id: String,
        lease_owner: String,
        lease_generation: String,
        query: String,
        operation_name: Option<String>,
        variables: JsValue,
        data: JsValue,
        generation: Option<String>,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let transaction = parse_transaction_id(&transaction_id)?;
            let claim = MutationClaimToken {
                owner: lease_owner,
                generation: parse_u64(&lease_generation, "lease generation")?,
            };
            let vars = parse_variables(variables)?;
            let data: serde_json::Value = serde_wasm_bindgen::from_value(data).map_err(err_js)?;
            let generation = Some(
                generation
                    .ok_or_else(|| err_js("missing cache response generation"))?
                    .parse::<uuid::Uuid>()
                    .map_err(err_js)?,
            );
            let admitted = state
                .engine_mut()?
                .snapshot_is_current(generation)
                .await
                .map_err(err_js)?;
            let projection_data = if admitted {
                data.clone()
            } else {
                serde_json::json!({})
            };

            // The passes below share one normalization of the response.
            let response_schema = state.engine_mut()?.schema_snapshot();
            let response = WriteResponse::new(
                &response_schema,
                &query,
                operation_name.as_deref(),
                &vars,
                &projection_data,
            );
            // The engine settles a response that does not normalize without
            // its content, so nothing is projected from it.
            let projections = if response.normalizes() {
                let projections = authoritative_projection_mutations(
                    &response_schema,
                    &query,
                    operation_name.as_deref(),
                    &projection_data,
                )
                .map_err(err_js)?;
                let projections =
                    write_passes(state.engine_mut()?, &response, true, projections).await;
                state.write_passes_result(projections)?
            } else {
                Vec::new()
            };
            let result = state
                .engine_mut()?
                .commit_optimistic_write_in_generation(
                    transaction,
                    claim,
                    NetworkWrite {
                        query: &query,
                        operation_name: operation_name.as_deref(),
                        variables: &vars,
                        data: &data,
                        identity: None,
                    },
                    projections,
                    generation,
                )
                .await;
            let result = state.engine_result(result)?;

            let result = match result {
                CommitOptimisticWriteResult::Failed(result) => {
                    JsCommitOptimisticWriteResult::Failed {
                        error: result.error,
                        replacement_transaction_id: result
                            .replacement_transaction_id
                            .map(|id| id.to_string()),
                        result: js_write_result(result.write_result, &ops.borrow()),
                    }
                }
                CommitOptimisticWriteResult::Committed(result) => {
                    JsCommitOptimisticWriteResult::Committed {
                        result: js_write_result(result, &ops.borrow()),
                    }
                }
                CommitOptimisticWriteResult::CommittedSuperseded(result) => {
                    JsCommitOptimisticWriteResult::CommittedSuperseded {
                        replacement_transaction_id: result.replacement_transaction_id.to_string(),
                        result: js_write_result(result.write_result, &ops.borrow()),
                    }
                }
            };
            to_js(&result)
        })
    }

    /// Permanently fails a claimed mutation and removes its optimistic
    /// contribution.
    #[wasm_bindgen(js_name = rollbackOptimisticWrite)]
    pub fn rollback_optimistic_write(
        &self,
        transaction_id: String,
        lease_owner: String,
        lease_generation: String,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let transaction = parse_transaction_id(&transaction_id)?;
            let claim = MutationClaimToken {
                owner: lease_owner,
                generation: parse_u64(&lease_generation, "lease generation")?,
            };
            let result = state
                .engine_mut()?
                .rollback_optimistic_write_with_outcome(transaction, claim)
                .await;
            let result = match state.engine_result(result)? {
                RollbackOptimisticWriteResult::RolledBack(result) => {
                    JsRollbackOptimisticWriteResult::RolledBack {
                        result: js_write_result(result, &ops.borrow()),
                    }
                }
                RollbackOptimisticWriteResult::DiscardedSuperseded(result) => {
                    JsRollbackOptimisticWriteResult::DiscardedSuperseded {
                        replacement_transaction_id: result.replacement_transaction_id.to_string(),
                        result: js_write_result(result.write_result, &ops.borrow()),
                    }
                }
            };
            to_js(&result)
        })
    }

    /// Evicts externally-changed records from the hot tier (cross-tab
    /// broadcasts, push invalidation). Resolves to the affected local
    /// operation ids.
    #[wasm_bindgen(js_name = invalidateKeys)]
    pub fn invalidate_keys(&self, keys: Vec<String>) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let mut projections = dirty_projection_mutations(&keys);
            projections.extend(soup_filter_cache_adapter::mail::dirty_updates(&keys));
            projections.extend(
                notification_deletion_updates(state.engine_mut()?.storage(), &keys, true)
                    .await
                    .map_err(err_js)?,
            );
            let keys: Vec<EntityKey<'static>> =
                keys.into_iter().map(|key| EntityKey(key.into())).collect();
            projections.extend(
                soup_filter_cache_adapter::properties::deletion_updates(
                    state.engine_mut()?.storage(),
                    &keys.iter().map(ToString::to_string).collect::<Vec<_>>(),
                )
                .await
                .map_err(|error| state.mail_projection_error(error))?,
            );
            let projections = soup_filter_cache_adapter::properties::current_mutations(projections);
            let result = state
                .engine_mut()?
                .invalidate_keys_with_projections(&keys, projections)
                .await;
            let affected = state.engine_result(result)?;
            to_js(&JsAffectedOperationsResult {
                revision: affected.revision.to_string(),
                affected_ops: ops.borrow().names(affected.value),
            })
        })
    }

    /// Deletes stale records from memory and Turso after a server-side
    /// mutation and resolves to affected local operation ids.
    #[wasm_bindgen(js_name = deleteKeys)]
    pub fn delete_keys(&self, keys: Vec<String>) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.ensure_callable()?;
            let projections = soup_filter_cache_adapter::host_projections::deletion_projections(
                state.engine_mut()?,
                &keys,
            )
            .await;
            let projections = match projections {
                Ok(projections) => projections,
                Err(failure) => return Err(state.projection_failure(failure)),
            };
            let keys: Vec<EntityKey<'static>> =
                keys.into_iter().map(|key| EntityKey(key.into())).collect();
            let result = state
                .engine_mut()?
                .delete_keys_with_projection_changes(&keys, projections)
                .await;
            let affected = state.engine_result(result)?;
            to_js(&JsAffectedOperationsResult {
                revision: affected.revision.to_string(),
                affected_ops: ops.borrow().names(affected.value),
            })
        })
    }

    /// Reloads optimistic layers after another engine changes the durable
    /// queue and returns locally affected operations.
    #[wasm_bindgen(js_name = refreshOptimisticQueue)]
    pub fn refresh_optimistic_queue(&self) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            let result = state.engine_mut()?.refresh_optimistic_queue().await;
            let result = state.engine_result(result)?;
            to_js(&js_write_result(result, &ops.borrow()))
        })
    }

    /// Reacts to a cache reset performed by another engine instance sharing
    /// the same storage (cross-tab broadcast). Drops local in-memory state
    /// and resolves to every local operation id (all must re-execute).
    #[wasm_bindgen(js_name = externalReset)]
    pub fn external_reset(&self) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.forget_prepared_projections();
            let result = state.engine_mut()?.external_reset();
            let affected = state.engine_result(result)?;
            to_js(&JsAffectedOperationsResult {
                revision: affected.revision.to_string(),
                affected_ops: ops.borrow().names(affected.value),
            })
        })
    }

    /// Unregisters an operation (urql teardown).
    #[wasm_bindgen(js_name = teardownOperation)]
    pub fn teardown_operation(&self, op_id: String) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            let engine = state.engine_mut()?;
            if let Some(id) = ops.borrow_mut().remove(&op_id) {
                engine.teardown_operation(id);
            }
            Ok(JsValue::UNDEFINED)
        })
    }

    /// Says that whoever may have queued writes was told what the open reported
    /// lost. Until then every later open reports it again.
    #[wasm_bindgen(js_name = queueLossTold)]
    pub fn queue_loss_told(&self) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            // Once closed, the side file is the next open's.
            state.ensure_callable()?;
            if state.loss_to_tell {
                salvage::told(&state.sidecar).await?;
                state.loss_to_tell = false;
            }
            Ok(JsValue::UNDEFINED)
        })
    }

    /// Drops all cached state, including the durable mutation queue and any
    /// copy of it kept beside the database. Rejects when that copy stays.
    pub fn clear(&self) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.forget_prepared_projections();
            // A run's saved state goes with the records it described.
            state.sync_run = None;
            let forgotten = salvage::forget(&state.sidecar).await;
            let result = state.engine_mut()?.clear().await;
            let revision = state.engine_result(result)?;
            forgotten?;
            to_js(&JsRevisionResult {
                revision: revision.to_string(),
            })
        })
    }

    /// Physically resets and recreates this instance's OPFS database while
    /// retaining the exclusive owner lock. The instance remains usable after
    /// the fresh engine has been installed.
    #[wasm_bindgen(js_name = physicalReset)]
    pub fn physical_reset(&self) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            // The engine being reset was built with it, so the worker keeps it.
            let schema = runtime_schema()?;
            state.forget_prepared_projections();
            let engine = state.engine.take().ok_or_else(|| {
                if state.reset_required {
                    err_js("cache engine requires worker replacement")
                } else {
                    closed_js_error()
                }
            })?;
            // A run's saved state goes with the database it described.
            state.sync_run = None;
            let scope = state.scope.clone();
            let hot_capacity = state.hot_capacity;
            let owner = match discard_storage(engine.into_storage(), &state.sidecar).await {
                Ok(owner) => owner,
                Err(error) => {
                    state.reset_required = true;
                    return Err(error);
                }
            };
            let adopted = match open_storage(&scope, owner, Crossing::default()).await {
                Ok(opened) => adopted_engine(&scope, opened, hot_capacity, schema).await,
                Err(error) => Err(error),
            };
            let adopted = match adopted {
                Ok(adopted) => adopted,
                Err(error) => {
                    state.reset_required = true;
                    return Err(error);
                }
            };
            state.sidecar = adopted.sidecar;
            state.loss_to_tell = adopted.queue.lost();
            state.engine = Some(adopted.engine);
            state.mail_generation = soup_filter_cache_adapter::mail::new_generation();
            state.reset_required = false;
            Ok(JsValue::UNDEFINED)
        })
    }

    /// Consumes the engine, closes Turso and all OPFS handles, then preserves a
    /// healthy database or resets a latched-unhealthy database before releasing
    /// the exclusive owner lock. Every later instance method rejects.
    pub fn close(&self) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            state.prepared_write = None;
            let engine = state.engine.take().ok_or_else(|| {
                if state.reset_required {
                    err_js("cache engine requires worker replacement")
                } else {
                    closed_js_error()
                }
            })?;
            state.sync_run = None;
            let closed =
                close_storage(&state.scope, engine.into_storage(), state.reset_required).await;
            let owner = match closed {
                Ok(owner) => owner,
                Err(error) => {
                    state.reset_required = true;
                    return Err(error);
                }
            };
            if let Err(error) = owner.release().await {
                state.reset_required = true;
                return Err(err_js(error));
            }
            state.reset_required = false;
            Ok(JsValue::UNDEFINED)
        })
    }
}

#[cfg(test)]
impl CacheEngine {
    async fn arm_storage_fault(&self, fault: TestStorageFault) {
        let state = self.state.lock().await;
        state
            .engine
            .as_ref()
            .expect("test cache contains an engine")
            .storage()
            .arm(fault);
    }

    /// Zeroes the write counters, so a test counts only what follows: every
    /// `writeQuery` reads projections too.
    async fn reset_write_counters(&self) {
        let mut state = self.state.lock().await;
        state.projection_reads = 0;
        state.staged_commits = 0;
        state.stages_kept = 0;
    }
}
