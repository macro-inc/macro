//! Storage abstraction: the cold tier behind the in-memory hot tier.
//!
//! Implementations: in-memory (tests) and Turso over OPFS (browser) or native
//! filesystem IO (Tauri). Futures are [`MaybeSend`]: `Send` on native targets (so
//! hosts can drive the engine from a multi-threaded runtime), unbounded on
//! wasm — wasm futures aren't
//! `Send`.

use crate::calendar::{CalendarRangeRow, CalendarSpan, CalendarSyncState, project_calendar_range};
use crate::channel_timeline::{ChannelEntries, ChannelGuard, ChannelGuardQuery, ChannelWrite};
use crate::predicate::reconciliation::{
    PredicateBaselineEntry, PredicateMembership, PredicateReconciliation, predicate_membership,
    reconcile_predicate_baseline,
};
use crate::predicate::{
    OptimisticShadowReconciliation, OptimisticUpsertReconciliation, PredicateIndexStorage,
    PredicateQueryResult, ProjectionMutation, ProjectionState, StagedOptimisticProjection,
    StagedOptimisticProjectionOwner, apply_authoritative_projection_mutations,
};
use crate::queue::{
    ClaimedMutation, MutationClaimRequest, MutationClaimToken, MutationId, MutationQueueSnapshot,
    MutationUpsertKind, MutationUpsertResult, NewQueuedMutation, PersistedOptimisticLayer,
    QueuedMutation,
};
use crate::search::{
    SearchCursor, SearchDocument, SearchDocumentRef, SearchProfile, SearchQuery,
    project_search_documents,
};
use crate::sync::SyncLaneRow;
use crate::value::{EntityKey, Record};
use maybe_send::MaybeSend;
use predicate_index::{
    EffectiveOptimisticProjection, IndexDocument, PendingOptimisticProjection,
    RecordKey as PredicateRecordKey, evaluate_reference,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

mod calendar;
mod channel_timeline;
mod sync;

/// Whether a storage implementation can provide queue diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QueueDiagnosticsAvailability {
    /// This compatibility implementation has no authoritative diagnostics.
    #[default]
    Unavailable,
    /// The depth and oldest timestamp were read from authoritative storage.
    Available,
}

/// Payload-free durable mutation queue diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QueueDiagnostics {
    /// Whether the numeric snapshot is authoritative.
    pub availability: QueueDiagnosticsAvailability,
    /// Number of durable mutations waiting for settlement.
    pub depth: u64,
    /// Oldest durable enqueue timestamp, or `None` when the queue is empty.
    pub oldest_created_at_ms: Option<i64>,
}

/// Where a storage stands in its history of commits. Two equal positions
/// from one storage mean it committed nothing in between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WritePosition {
    /// Changes whenever the storage starts its history over, such as a new log.
    pub epoch: u64,
    /// Advances with every commit within an epoch.
    pub offset: u64,
}

/// The durable reads a projection pass makes before a write. Every
/// [`Storage`] serves them; [`crate::engine::PassReads`] serves them through
/// the engine's hot tier and reads each key once, so the write that follows
/// does not read again.
pub trait DurableRead {
    type Error: std::error::Error + MaybeSend + 'static;
    /// The storage underneath, for the reads this trait does not cover.
    type Storage: crate::predicate::PredicateIndexStorage<Error = Self::Error>;

    /// The storage underneath.
    fn storage(&self) -> &Self::Storage;

    /// Durable records aligned with `keys`, as [`Storage::get_batch`].
    fn read_records(
        &self,
        keys: &[EntityKey<'_>],
    ) -> impl Future<Output = Result<Vec<Option<Record>>, Self::Error>> + MaybeSend;

    /// Projection states aligned with `keys`, as
    /// [`Storage::load_projection_states`].
    fn read_projection_states(
        &self,
        keys: &[PredicateRecordKey],
    ) -> impl Future<Output = Result<Vec<Option<ProjectionState>>, Self::Error>> + MaybeSend;

    /// The queued mutations, as [`Storage::load_mutation_queue`].
    fn read_mutation_queue(
        &self,
    ) -> impl Future<Output = Result<Vec<QueuedMutation>, Self::Error>> + MaybeSend;
}

impl<S: crate::predicate::PredicateIndexStorage> DurableRead for S {
    type Error = S::Error;
    type Storage = S;

    fn storage(&self) -> &S {
        self
    }

    fn read_records(
        &self,
        keys: &[EntityKey<'_>],
    ) -> impl Future<Output = Result<Vec<Option<Record>>, Self::Error>> + MaybeSend {
        self.get_batch(keys)
    }

    fn read_projection_states(
        &self,
        keys: &[PredicateRecordKey],
    ) -> impl Future<Output = Result<Vec<Option<ProjectionState>>, Self::Error>> + MaybeSend {
        self.load_projection_states(keys)
    }

    fn read_mutation_queue(
        &self,
    ) -> impl Future<Output = Result<Vec<QueuedMutation>, Self::Error>> + MaybeSend {
        self.load_mutation_queue()
    }
}

/// What [`Storage::upsert_mutation_and_claim`] returns: the upsert, and the
/// claim made after it, whose failure leaves the upsert standing.
pub type UpsertAndClaim<E> = (MutationUpsertResult, Result<Option<ClaimedMutation>, E>);

/// Async KV over normalized records. Batch-oriented by design: the engine
/// issues one `get_batch` per denormalization round, never per record.
pub trait Storage: MaybeSend {
    type Error: std::error::Error + MaybeSend + 'static;

    /// The current [`WritePosition`], or `None` when this storage does not
    /// track one. Engines reuse what they read for a write only while it
    /// holds still, so `None` turns that off.
    fn write_position(&self) -> Option<WritePosition> {
        None
    }

    /// Atomically replace copied layers and recomposed shadows for affected keys.
    /// Preserve all other shadows and authored command metadata.
    fn replace_optimistic_layers(
        &mut self,
        layers: &[(MutationId, PersistedOptimisticLayer)],
        affected_projection_keys: &[predicate_index::RecordKey],
        projections: &[predicate_index::EffectiveOptimisticProjection],
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;

    /// Enumerate raw normalized keys of one type, including hidden, partial and
    /// unprojected records. The exclusive cursor is the entity ID; at most 500
    /// keys are returned. Mutation commands are separate and remain untouched.
    fn record_keys(
        &self,
        typename: &str,
        after_id: Option<&str>,
        limit: usize,
    ) -> impl Future<Output = Result<Vec<EntityKey<'static>>, Self::Error>> + MaybeSend;

    /// Enumerate authoritative predicate keys even when their normalized record
    /// is absent. Uses the same exclusive ID cursor and 500-key page bound.
    fn projection_keys(
        &self,
        typename: &str,
        after_id: Option<&str>,
        limit: usize,
    ) -> impl Future<Output = Result<Vec<EntityKey<'static>>, Self::Error>> + MaybeSend;

    /// Fetches records; result is aligned with `keys` (`None` = absent).
    fn get_batch(
        &self,
        keys: &[EntityKey<'_>],
    ) -> impl Future<Output = Result<Vec<Option<Record>>, Self::Error>> + MaybeSend;

    /// Upserts records atomically (all-or-nothing per batch).
    fn put_batch(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;

    /// [`Self::put_batch`] for state the engine trusts after a crash, such as
    /// the permission marker: the records are on disk when it returns. A
    /// backend whose COMMITs do not flush overrides it.
    fn put_batch_durable(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend {
        self.put_batch(entries)
    }

    /// Atomically upserts records and generic projection lifecycle changes.
    fn put_batch_with_projections(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;

    /// [`Self::put_batch_with_projections`] with borrowed records, for a caller
    /// that keeps them. The default clones them.
    fn put_records_with_projections(
        &mut self,
        entries: &[(EntityKey<'static>, Record)],
        projections: Vec<ProjectionMutation>,
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend {
        self.put_batch_with_projections(entries.to_vec(), projections)
    }

    /// Reads what is held of channel entries, sync state and coverage, in one
    /// read.
    fn load_channel_guard(
        &self,
        query: &ChannelGuardQuery,
    ) -> impl Future<Output = Result<ChannelGuard, Self::Error>> + MaybeSend;

    /// Reads the keys of one channel's entries.
    fn load_channel_entries(
        &self,
        channel_id: &str,
        entries: ChannelEntries<'_>,
    ) -> impl Future<Output = Result<Vec<EntityKey<'static>>, Self::Error>> + MaybeSend;

    /// Atomically applies a channel write, then
    /// [`Self::put_records_with_projections`].
    fn put_channel_records(
        &mut self,
        entries: &[(EntityKey<'static>, Record)],
        projections: Vec<ProjectionMutation>,
        channel: &ChannelWrite,
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;

    /// Deletes records (absent keys are ignored).
    fn delete_batch(
        &mut self,
        keys: &[EntityKey<'static>],
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;

    /// Streams compact text matches from one indexed profile/bucket, without
    /// collecting the bucket or decoding normalized records. May return a
    /// superset of matches; must not omit matches or limit before ranking.
    fn visit_search_documents(
        &self,
        profile: SearchProfile,
        bucket: &str,
        query: &SearchQuery,
        visit: impl FnMut(SearchDocumentRef<'_>) + MaybeSend,
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;

    /// Streams normalized contact records after the existing text prefilter.
    /// Extra ranking/exclusion facts are evaluated before any result limit.
    fn visit_contact_records(
        &self,
        query: &SearchQuery,
        visit: impl FnMut(&EntityKey<'_>, &Record) + MaybeSend,
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;

    /// Execute the name-policy read into its bounded core collector. Indexed
    /// adapters may probe then fall back to a complete matching stream; a work
    /// budget is never completion evidence. The engine owns scope admission.
    fn visit_name_search(
        &self,
        read: &mut crate::people::name_search::reader::NameSearchRead<'_>,
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;

    /// Visit one raw contact-record page in key order. Return its last visited
    /// position only when more records exist. Never accumulate the corpus.
    fn scan_contact_records(
        &self,
        after: Option<&str>,
        limit: usize,
        visit: impl FnMut(&EntityKey<'_>, &Record) + MaybeSend,
    ) -> impl Future<Output = Result<Option<String>, Self::Error>> + MaybeSend;

    /// Execute filtering, aggregation and limits in local storage. Unsupported
    /// implementations must refuse; collecting the directory is not a fallback.
    fn read_people_sql(
        &self,
        viewer: &str,
        plan: &crate::people::sql::PeopleSqlPlan,
    ) -> impl Future<Output = Result<crate::people::sql::PeopleSqlResult, Self::Error>> + MaybeSend;

    /// Reads one bucket in indexed recent order. `after` is exclusive.
    fn browse_search_documents(
        &self,
        _profile: SearchProfile,
        _bucket: &str,
        _after: Option<&SearchCursor>,
        _limit: usize,
    ) -> impl Future<Output = Result<Vec<SearchDocument>, Self::Error>> + MaybeSend {
        async { Ok(Vec::new()) }
    }

    /// Atomically inserts or replaces a mutation by its caller UUID.
    fn enqueue_mutation(
        &mut self,
        entry: NewQueuedMutation,
    ) -> impl Future<Output = Result<MutationId, Self::Error>> + MaybeSend {
        let now_ms = entry.mutation.created_at_ms;
        async move {
            self.upsert_mutation_with_shadow(
                entry,
                now_ms,
                OptimisticUpsertReconciliation::default(),
            )
            .await
            .map(|result| result.id)
        }
    }

    /// Convenience upsert that assigns all supplied shadows to the new tail row.
    fn enqueue_mutation_with_shadow(
        &mut self,
        entry: NewQueuedMutation,
        projections: Vec<PendingOptimisticProjection>,
    ) -> impl Future<Output = Result<MutationId, Self::Error>> + MaybeSend {
        let now_ms = entry.mutation.created_at_ms;
        let mut affected_keys = projections
            .iter()
            .map(|projection| projection.state.record_key().clone())
            .collect::<Vec<_>>();
        affected_keys.sort();
        let mut replacements = projections
            .into_iter()
            .map(|projection| StagedOptimisticProjection {
                owner: StagedOptimisticProjectionOwner::Enqueued,
                state: projection.state,
                uncertainty: projection.uncertainty,
            })
            .collect::<Vec<_>>();
        replacements.sort_by(|left, right| left.state.record_key().cmp(right.state.record_key()));
        let reconciliation = OptimisticUpsertReconciliation {
            expected_queue: None,
            affected_keys,
            replacements,
        };
        async move {
            self.upsert_mutation_with_shadow(entry, now_ms, reconciliation)
                .await
                .map(|result| result.id)
        }
    }

    /// Atomically inserts or replaces a mutation, its layer, and effective shadows.
    ///
    /// A live UUID collision retains and supersedes the old row. Any other
    /// collision removes the old row. Storage resolves `Enqueued` projection
    /// owners to the fresh ID assigned inside the same transaction and rejects
    /// an expected queue snapshot that no longer matches.
    fn upsert_mutation_with_shadow(
        &mut self,
        entry: NewQueuedMutation,
        now_ms: i64,
        reconciliation: OptimisticUpsertReconciliation,
    ) -> impl Future<Output = Result<MutationUpsertResult, Self::Error>> + MaybeSend;

    /// [`Self::upsert_mutation_with_shadow`], then
    /// [`Self::claim_next_mutation`]. The upsert's result decides the outer
    /// `Result`; a failed claim is nested and never undoes the upsert.
    ///
    /// A backend whose writes each pay a flush overrides this to write both
    /// in one transaction. It then writes the upsert alone after a failed
    /// claim, unless undoing the claim failed, which is a reset.
    fn upsert_mutation_and_claim(
        &mut self,
        entry: NewQueuedMutation,
        now_ms: i64,
        reconciliation: OptimisticUpsertReconciliation,
        claim: MutationClaimRequest,
    ) -> impl Future<Output = Result<UpsertAndClaim<Self::Error>, Self::Error>> + MaybeSend {
        async move {
            let upsert = self
                .upsert_mutation_with_shadow(entry, now_ms, reconciliation)
                .await?;
            let claimed = self.claim_next_mutation(claim).await;
            Ok((upsert, claimed))
        }
    }

    /// Loads authoritative projection states aligned with `keys`.
    fn load_projection_states(
        &self,
        keys: &[PredicateRecordKey],
    ) -> impl Future<Output = Result<Vec<Option<ProjectionState>>, Self::Error>> + MaybeSend {
        async { Ok(vec![None; keys.len()]) }
    }

    /// Loads current effective optimistic shadows aligned with `keys`.
    fn load_optimistic_projections(
        &self,
        keys: &[PredicateRecordKey],
    ) -> impl Future<Output = Result<Vec<Option<EffectiveOptimisticProjection>>, Self::Error>> + MaybeSend
    {
        async { Ok(vec![None; keys.len()]) }
    }

    /// Loads the complete mutation queue in ascending id order.
    fn load_mutation_queue(
        &self,
    ) -> impl Future<Output = Result<Vec<QueuedMutation>, Self::Error>> + MaybeSend;

    /// Returns only queue depth and the oldest enqueue timestamp.
    ///
    /// The default preserves source compatibility for external storage
    /// implementations and explicitly reports diagnostics as unavailable.
    /// Production backends override it with an authoritative aggregate query.
    fn queue_diagnostics(
        &self,
    ) -> impl Future<Output = Result<QueueDiagnostics, Self::Error>> + MaybeSend {
        async { Ok(QueueDiagnostics::default()) }
    }

    /// Claims the oldest mutation when it is runnable and not actively leased.
    /// Later mutations are never skipped.
    fn claim_next_mutation(
        &mut self,
        request: MutationClaimRequest,
    ) -> impl Future<Output = Result<Option<ClaimedMutation>, Self::Error>> + MaybeSend;

    /// Retains a retryable mutation and its optimistic layer, releases its
    /// lease, and records the next eligible attempt time. Server failures also
    /// increment the retry budget atomically. Returns `false` when the claim is stale.
    fn defer_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        next_attempt_at_ms: i64,
        error: String,
        server_failure: bool,
    ) -> impl Future<Output = Result<bool, Self::Error>> + MaybeSend;

    /// Atomically writes the real response records and removes the mutation
    /// plus optimistic layer. Returns `false` when the claim is stale.
    fn complete_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        entries: Vec<(EntityKey<'static>, Record)>,
    ) -> impl Future<Output = Result<bool, Self::Error>> + MaybeSend;

    /// Atomically settles a mutation with real records and projection changes.
    fn complete_mutation_with_projections(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> impl Future<Output = Result<bool, Self::Error>> + MaybeSend;

    /// Atomically commits authority with its channel write, removes the strict
    /// head, and reconciles shadows.
    fn complete_mutation_with_shadow(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
        reconciliation: OptimisticShadowReconciliation,
        channel: &ChannelWrite,
    ) -> impl Future<Output = Result<bool, Self::Error>> + MaybeSend;

    /// Atomically removes a permanently failed mutation and its optimistic
    /// layer. Returns `false` when the claim is stale.
    fn discard_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
    ) -> impl Future<Output = Result<bool, Self::Error>> + MaybeSend;

    /// Atomically removes the strict head and reconciles affected shadows.
    fn discard_mutation_with_shadow(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        reconciliation: OptimisticShadowReconciliation,
    ) -> impl Future<Output = Result<bool, Self::Error>> + MaybeSend {
        let _ = reconciliation;
        self.discard_mutation(id, claim)
    }

    /// Drops records, queued mutations, and optimistic layers (logout or
    /// identity mismatch).
    fn clear(&mut self) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;

    /// Atomically replaces the entire cache, including its identity witness.
    /// A definite failure preserves the previous records, projections, and queue.
    /// An uncertain commit must retire the adapter until durable recovery; it
    /// must never expose a partially applied reset through a usable connection.
    fn reset_with_records(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;
}

/// Durable streamed-sync state: per-lane progress rows and lane membership
/// (lane id to record keys). It describes cached records, so `clear`,
/// `reset_with_records`, and storage replacement wipe it with them, and
/// deleting records (`delete_batch*`) drops their member rows in the same
/// transaction.
pub trait SyncStorage: Storage {
    /// Every saved lane row, ordered by lane id.
    fn load_sync_lanes(
        &self,
    ) -> impl Future<Output = Result<Vec<SyncLaneRow>, Self::Error>> + MaybeSend;

    /// Upserts a lane row and adds `members` to that lane, atomically.
    fn save_sync_lane(
        &mut self,
        row: SyncLaneRow,
        members: Vec<EntityKey<'static>>,
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;

    /// One streamed sync page in one transaction: upserts `records` and
    /// applies `projections` as [`Storage::put_batch_with_projections`] does,
    /// then saves `lane` and adds `members` as [`Self::save_sync_lane`] does.
    fn write_sync_page(
        &mut self,
        records: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
        lane: SyncLaneRow,
        members: Vec<EntityKey<'static>>,
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;

    /// Keys recorded as members of any of `lanes`, each once, in key order.
    fn load_sync_members(
        &self,
        lanes: &[String],
    ) -> impl Future<Output = Result<Vec<EntityKey<'static>>, Self::Error>> + MaybeSend;

    /// Upserts `records` and forgets every lane's state and members,
    /// atomically: a permission change is about to retire records the lanes
    /// say they fetched, so every lane runs whole next time. The records are
    /// the permission marker, so they are on disk when it returns, as with
    /// [`Storage::put_batch_durable`].
    fn put_batch_forgetting_sync(
        &mut self,
        records: Vec<(EntityKey<'static>, Record)>,
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;
}

/// Hash-map storage for tests and as the Phase 1 default.
#[derive(Clone, Debug, Default)]
pub struct InMemoryStorage {
    records: HashMap<EntityKey<'static>, Record>,
    search_documents: HashMap<(SearchProfile, EntityKey<'static>), SearchDocument>,
    projections: HashMap<PredicateRecordKey, ProjectionState>,
    optimistic_projections: HashMap<PredicateRecordKey, EffectiveOptimisticProjection>,
    mutations: BTreeMap<MutationId, InMemoryQueuedMutation>,
    next_mutation_id: MutationId,
    record_get_count: Arc<AtomicUsize>,
    search_query_count: Arc<AtomicUsize>,
    search_rows_visited: Arc<AtomicUsize>,
    mutation_queue_load_count: Arc<AtomicUsize>,
    calendar_ranges: HashMap<EntityKey<'static>, CalendarRangeRow>,
    calendar_coverage: Vec<CalendarSpan>,
    calendar_sync: CalendarSyncState,
    channel: channel_timeline::InMemoryChannels,
    sync_lanes: BTreeMap<String, String>,
    sync_members: std::collections::BTreeSet<(String, EntityKey<'static>)>,
}

#[derive(Clone, Debug)]
struct InMemoryQueuedMutation {
    uuid: uuid::Uuid,
    superseded: bool,
    mutation: crate::queue::StoredMutation,
    optimistic: crate::queue::PersistedOptimisticLayer,
}

impl InMemoryStorage {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Writes one record with every derived row, like a relational write-through.
    fn write_record(&mut self, key: EntityKey<'static>, record: Record) {
        self.search_documents
            .retain(|(_, existing_key), _| existing_key != &key);
        for document in project_search_documents(&key, &record) {
            self.search_documents
                .insert((document.profile, key.clone()), document);
        }
        match project_calendar_range(&key, &record) {
            Some(row) => {
                self.calendar_ranges.insert(key.clone(), row);
            }
            None => {
                self.calendar_ranges.remove(&key);
            }
        }
        self.channel.write_record(&key, &record);
        self.records.insert(key, record);
    }

    /// Deletes one record with every derived row.
    fn remove_record(&mut self, key: &EntityKey<'static>) {
        self.records.remove(key);
        self.search_documents
            .retain(|(_, existing_key), _| existing_key != key);
        self.calendar_ranges.remove(key);
        self.channel.drop_row(key);
    }

    fn rebase_projections(&mut self, keys: &[PredicateRecordKey]) {
        let sources = self
            .mutations
            .iter()
            .map(|(id, row)| {
                (
                    *id,
                    crate::queue::decode_optimistic_source(&row.optimistic.optimistic_data_json)
                        .expect("valid queued source"),
                )
            })
            .collect::<Vec<_>>();
        let layers = sources
            .iter()
            .map(
                |(owner, source)| crate::predicate::ProjectionMutationLayer {
                    owner: *owner,
                    mutations: &source.projection_mutations,
                },
            )
            .collect::<Vec<_>>();
        for key in keys {
            self.optimistic_projections.remove(key);
            if let Some(shadow) = crate::predicate::compose_effective_optimistic_projection(
                key,
                self.projections.get(key),
                &layers,
            )
            .expect("valid projection layers")
            {
                self.optimistic_projections.insert(key.clone(), shadow);
            }
        }
    }

    /// Number of normalized-record get calls (test diagnostics).
    pub fn record_get_count(&self) -> usize {
        self.record_get_count.load(Ordering::Relaxed)
    }

    /// Number of text queries against storage (test diagnostics).
    pub fn search_query_count(&self) -> usize {
        self.search_query_count.load(Ordering::Relaxed)
    }

    /// Number of matching compact rows passed to visitors (test diagnostics).
    pub fn search_rows_visited(&self) -> usize {
        self.search_rows_visited.load(Ordering::Relaxed)
    }

    /// Number of full mutation-queue loads (test diagnostics).
    pub fn mutation_queue_load_count(&self) -> usize {
        self.mutation_queue_load_count.load(Ordering::Relaxed)
    }
}

impl Storage for InMemoryStorage {
    type Error = Infallible;

    async fn projection_keys(
        &self,
        typename: &str,
        after_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<EntityKey<'static>>, Self::Error> {
        let mut keys: Vec<_> = self
            .projections
            .keys()
            .map(|key| EntityKey(key.as_str().to_owned().into()))
            .filter(|key| {
                key.typename() == Some(typename)
                    && key
                        .id()
                        .is_some_and(|id| after_id.is_none_or(|after| id > after))
            })
            .collect();
        keys.sort();
        keys.truncate(limit.min(500));
        Ok(keys)
    }

    async fn record_keys(
        &self,
        typename: &str,
        after_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<EntityKey<'static>>, Self::Error> {
        let mut keys: Vec<_> = self
            .records
            .keys()
            .filter(|key| {
                key.typename() == Some(typename)
                    && key
                        .id()
                        .is_some_and(|id| after_id.is_none_or(|after| id > after))
            })
            .cloned()
            .collect();
        keys.sort();
        keys.truncate(limit.min(500));
        Ok(keys)
    }

    async fn visit_name_search(
        &self,
        read: &mut crate::people::name_search::reader::NameSearchRead<'_>,
    ) -> Result<(), Self::Error> {
        for (key, record) in &self.records {
            read.push(key, record, None);
        }
        if !read.prior_dm_targets().is_empty() {
            for (key, record) in &self.records {
                read.note_prior_alias(key, record);
            }
        }
        Ok(())
    }

    async fn scan_contact_records(
        &self,
        after: Option<&str>,
        limit: usize,
        mut visit: impl FnMut(&EntityKey<'_>, &Record) + MaybeSend,
    ) -> Result<Option<String>, Self::Error> {
        let mut selected = BTreeMap::new();
        for (key, record) in &self.records {
            if key.typename() != Some("GraphqlContact") {
                continue;
            }
            let Some(id) = key.id() else {
                continue;
            };
            if after.is_some_and(|after| id <= after) {
                continue;
            }
            selected.insert(id, (key, record));
            if selected.len() > limit + 1 {
                selected.pop_last();
            }
        }
        let more = selected.len() > limit;
        if more {
            selected.pop_last();
        }
        let next = more
            .then(|| selected.last_key_value().map(|(id, _)| (*id).to_owned()))
            .flatten();
        for (_, (key, record)) in selected {
            visit(key, record);
        }
        Ok(next)
    }

    async fn read_people_sql(
        &self,
        _viewer: &str,
        _plan: &crate::people::sql::PeopleSqlPlan,
    ) -> Result<crate::people::sql::PeopleSqlResult, Self::Error> {
        Ok(crate::people::sql::PeopleSqlResult::Unsupported)
    }

    async fn get_batch(&self, keys: &[EntityKey<'_>]) -> Result<Vec<Option<Record>>, Self::Error> {
        self.record_get_count.fetch_add(1, Ordering::Relaxed);
        Ok(keys.iter().map(|k| self.records.get(k).cloned()).collect())
    }

    async fn put_batch(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
    ) -> Result<(), Self::Error> {
        for (key, record) in entries {
            self.write_record(key, record);
        }
        Ok(())
    }

    async fn put_batch_with_projections(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> Result<(), Self::Error> {
        self.put_batch(entries).await?;
        let keys = projections
            .iter()
            .map(|mutation| mutation.record_key().clone())
            .collect::<Vec<_>>();
        apply_in_memory_projection_mutations(&mut self.projections, projections);
        self.rebase_projections(&keys);
        Ok(())
    }

    async fn load_channel_guard(
        &self,
        query: &ChannelGuardQuery,
    ) -> Result<ChannelGuard, Self::Error> {
        Ok(self.channel.guard(query))
    }

    async fn load_channel_entries(
        &self,
        channel_id: &str,
        entries: ChannelEntries<'_>,
    ) -> Result<Vec<EntityKey<'static>>, Self::Error> {
        Ok(self.channel.entries(channel_id, entries))
    }

    async fn put_channel_records(
        &mut self,
        entries: &[(EntityKey<'static>, Record)],
        projections: Vec<ProjectionMutation>,
        channel: &ChannelWrite,
    ) -> Result<(), Self::Error> {
        self.apply_channel_write(channel);
        self.put_records_with_projections(entries, projections)
            .await
    }

    async fn delete_batch(&mut self, keys: &[EntityKey<'static>]) -> Result<(), Self::Error> {
        for key in keys {
            self.remove_record(key);
        }
        self.sync_members
            .retain(|(_, member)| !keys.contains(member));
        Ok(())
    }

    async fn visit_search_documents(
        &self,
        profile: SearchProfile,
        bucket: &str,
        query: &SearchQuery,
        mut visit: impl FnMut(SearchDocumentRef<'_>) + MaybeSend,
    ) -> Result<(), Self::Error> {
        self.search_query_count.fetch_add(1, Ordering::Relaxed);
        for document in self.search_documents.values().filter(|document| {
            document.profile == profile
                && document.bucket == bucket
                && query.matches(&document.search_text)
        }) {
            self.search_rows_visited.fetch_add(1, Ordering::Relaxed);
            visit(document.as_borrowed());
        }
        Ok(())
    }

    async fn visit_contact_records(
        &self,
        query: &SearchQuery,
        mut visit: impl FnMut(&EntityKey<'_>, &Record) + MaybeSend,
    ) -> Result<(), Self::Error> {
        for document in self.search_documents.values().filter(|document| {
            document.profile == SearchProfile::QuickAccessV1
                && document.bucket == "person"
                && query.matches(&document.search_text)
        }) {
            if let Some(record) = self.records.get(&document.record_key) {
                visit(&document.record_key, record);
            }
        }
        Ok(())
    }

    async fn browse_search_documents(
        &self,
        profile: SearchProfile,
        bucket: &str,
        after: Option<&SearchCursor>,
        limit: usize,
    ) -> Result<Vec<SearchDocument>, Self::Error> {
        let mut documents: Vec<_> = self
            .search_documents
            .values()
            .filter(|document| document.profile == profile && document.bucket == bucket)
            .filter(|document| {
                after.is_none_or(|cursor| {
                    document.timestamp_ms < cursor.timestamp_ms
                        || (document.timestamp_ms == cursor.timestamp_ms
                            && crate::search::compare_record_keys(
                                &document.record_key,
                                &cursor.record_key,
                            )
                            .is_gt())
                })
            })
            .cloned()
            .collect();
        documents.sort_by(crate::search::compare_recent);
        documents.truncate(limit);
        Ok(documents)
    }

    async fn upsert_mutation_with_shadow(
        &mut self,
        entry: NewQueuedMutation,
        now_ms: i64,
        reconciliation: OptimisticUpsertReconciliation,
    ) -> Result<MutationUpsertResult, Self::Error> {
        debug_assert!(reconciliation.validate().is_ok());
        if let Some(expected) = &reconciliation.expected_queue {
            let actual = self
                .mutations
                .iter()
                .map(|(id, queued)| MutationQueueSnapshot {
                    id: *id,
                    uuid: queued.uuid,
                    superseded: queued.superseded,
                    lease_owner: queued.mutation.lease_owner.clone(),
                    lease_generation: queued.mutation.lease_generation,
                    lease_expires_at_ms: queued.mutation.lease_expires_at_ms,
                    next_attempt_at_ms: queued.mutation.next_attempt_at_ms,
                })
                .collect::<Vec<_>>();
            assert_eq!(&actual, expected, "stale in-memory mutation upsert plan");
        }

        let collision = self
            .mutations
            .iter()
            .find(|(_, queued)| queued.uuid == entry.uuid && !queued.superseded)
            .map(|(id, queued)| {
                (
                    *id,
                    crate::queue::collision_stays_active(
                        queued.mutation.lease_expires_at_ms,
                        now_ms,
                        queued.mutation.attempt_count > 0,
                        &queued.optimistic.optimistic_data_json,
                    ),
                )
            });
        let kind = match collision {
            None => MutationUpsertKind::Inserted,
            Some((id, true)) => {
                self.mutations
                    .get_mut(&id)
                    .expect("collision exists")
                    .superseded = true;
                MutationUpsertKind::AppendedAfterActive { active_id: id }
            }
            Some((id, false)) => {
                self.mutations.remove(&id);
                MutationUpsertKind::ReplacedPending { removed_id: id }
            }
        };

        self.next_mutation_id += 1;
        let id = self.next_mutation_id;
        self.mutations.insert(
            id,
            InMemoryQueuedMutation {
                uuid: entry.uuid,
                superseded: false,
                mutation: entry.mutation,
                optimistic: entry.optimistic,
            },
        );
        for key in reconciliation.affected_keys {
            self.optimistic_projections.remove(&key);
        }
        for replacement in reconciliation.replacements {
            let owner = match replacement.owner {
                StagedOptimisticProjectionOwner::Existing(owner) => owner,
                StagedOptimisticProjectionOwner::Enqueued => id,
            };
            debug_assert!(self.mutations.contains_key(&owner));
            self.optimistic_projections.insert(
                replacement.state.record_key().clone(),
                EffectiveOptimisticProjection {
                    owner,
                    state: replacement.state,
                    uncertainty: replacement.uncertainty,
                },
            );
        }
        Ok(MutationUpsertResult { id, kind })
    }

    async fn load_projection_states(
        &self,
        keys: &[PredicateRecordKey],
    ) -> Result<Vec<Option<ProjectionState>>, Self::Error> {
        Ok(keys
            .iter()
            .map(|key| self.projections.get(key).cloned())
            .collect())
    }

    async fn load_optimistic_projections(
        &self,
        keys: &[PredicateRecordKey],
    ) -> Result<Vec<Option<EffectiveOptimisticProjection>>, Self::Error> {
        Ok(keys
            .iter()
            .map(|key| self.optimistic_projections.get(key).cloned())
            .collect())
    }

    async fn replace_optimistic_layers(
        &mut self,
        layers: &[(MutationId, PersistedOptimisticLayer)],
        affected_projection_keys: &[predicate_index::RecordKey],
        projections: &[predicate_index::EffectiveOptimisticProjection],
    ) -> Result<(), Self::Error> {
        for (id, layer) in layers {
            if let Some(entry) = self.mutations.get_mut(id) {
                entry.optimistic = layer.clone();
            }
        }
        for key in affected_projection_keys {
            self.optimistic_projections.remove(key);
        }
        for projection in projections {
            self.optimistic_projections
                .insert(projection.state.record_key().clone(), projection.clone());
        }
        Ok(())
    }

    async fn load_mutation_queue(&self) -> Result<Vec<QueuedMutation>, Self::Error> {
        self.mutation_queue_load_count
            .fetch_add(1, Ordering::Relaxed);
        Ok(self
            .mutations
            .iter()
            .map(|(id, queued)| QueuedMutation {
                id: *id,
                uuid: queued.uuid,
                superseded: queued.superseded,
                mutation: queued.mutation.clone(),
                optimistic: queued.optimistic.clone(),
            })
            .collect())
    }

    async fn queue_diagnostics(&self) -> Result<QueueDiagnostics, Self::Error> {
        Ok(QueueDiagnostics {
            availability: QueueDiagnosticsAvailability::Available,
            depth: self.mutations.len() as u64,
            oldest_created_at_ms: self
                .mutations
                .values()
                .map(|queued| queued.mutation.created_at_ms)
                .min(),
        })
    }

    async fn claim_next_mutation(
        &mut self,
        request: MutationClaimRequest,
    ) -> Result<Option<ClaimedMutation>, Self::Error> {
        let Some((&id, queued)) = self.mutations.iter_mut().next() else {
            return Ok(None);
        };
        let mutation = &mut queued.mutation;
        if mutation
            .next_attempt_at_ms
            .is_some_and(|next| next > request.now_ms)
            || mutation
                .lease_expires_at_ms
                .is_some_and(|expiry| expiry > request.now_ms)
        {
            return Ok(None);
        }

        mutation.attempt_count = mutation.attempt_count.saturating_add(1);
        mutation.lease_generation = mutation.lease_generation.saturating_add(1);
        mutation.lease_owner = Some(request.owner);
        mutation.lease_expires_at_ms = Some(request.lease_expires_at_ms);
        mutation.next_attempt_at_ms = None;
        let generation = mutation.lease_generation;
        Ok(Some(ClaimedMutation {
            queued: QueuedMutation {
                id,
                uuid: queued.uuid,
                superseded: queued.superseded,
                mutation: mutation.clone(),
                optimistic: queued.optimistic.clone(),
            },
            lease_generation: generation,
        }))
    }

    async fn defer_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        next_attempt_at_ms: i64,
        error: String,
        server_failure: bool,
    ) -> Result<bool, Self::Error> {
        let Some(queued) = self.mutations.get_mut(&id) else {
            return Ok(false);
        };
        if !claim_matches(&queued.mutation, &claim) {
            return Ok(false);
        }
        let mutation = &mut queued.mutation;
        mutation.next_attempt_at_ms = Some(next_attempt_at_ms);
        mutation.last_error = Some(error);
        if server_failure {
            mutation.server_failure_count = mutation.server_failure_count.saturating_add(1);
        }
        mutation.lease_owner = None;
        mutation.lease_expires_at_ms = None;
        Ok(true)
    }

    async fn complete_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        entries: Vec<(EntityKey<'static>, Record)>,
    ) -> Result<bool, Self::Error> {
        self.complete_mutation_with_projections(id, claim, entries, Vec::new())
            .await
    }

    async fn complete_mutation_with_projections(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> Result<bool, Self::Error> {
        let Some(queued) = self.mutations.get(&id) else {
            return Ok(false);
        };
        if !claim_matches(&queued.mutation, &claim) {
            return Ok(false);
        }
        for (key, record) in entries {
            self.write_record(key, record);
        }
        apply_in_memory_projection_mutations(&mut self.projections, projections);
        self.mutations.remove(&id);
        self.optimistic_projections
            .retain(|_, projection| projection.owner != id);
        Ok(true)
    }

    async fn complete_mutation_with_shadow(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
        reconciliation: OptimisticShadowReconciliation,
        channel: &ChannelWrite,
    ) -> Result<bool, Self::Error> {
        if reconciliation.validate(id).is_err()
            || self.mutations.keys().copied().collect::<Vec<_>>() != reconciliation.expected_queue
        {
            return Ok(false);
        }
        let Some(queued) = self.mutations.get(&id) else {
            return Ok(false);
        };
        if !claim_matches(&queued.mutation, &claim) {
            return Ok(false);
        }
        for replacement in &reconciliation.replacements {
            if replacement.owner == id || !self.mutations.contains_key(&replacement.owner) {
                return Ok(false);
            }
        }
        self.apply_channel_write(channel);
        for (key, record) in entries {
            self.write_record(key, record);
        }
        apply_in_memory_projection_mutations(&mut self.projections, projections);
        self.mutations.remove(&id);
        for key in reconciliation.affected_keys {
            self.optimistic_projections.remove(&key);
        }
        for replacement in reconciliation.replacements {
            self.optimistic_projections
                .insert(replacement.state.record_key().clone(), replacement);
        }
        Ok(true)
    }

    async fn discard_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
    ) -> Result<bool, Self::Error> {
        let Some(queued) = self.mutations.get(&id) else {
            return Ok(false);
        };
        if !claim_matches(&queued.mutation, &claim) {
            return Ok(false);
        }
        self.mutations.remove(&id);
        self.optimistic_projections
            .retain(|_, projection| projection.owner != id);
        Ok(true)
    }

    async fn discard_mutation_with_shadow(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        reconciliation: OptimisticShadowReconciliation,
    ) -> Result<bool, Self::Error> {
        if reconciliation.validate(id).is_err()
            || self.mutations.keys().copied().collect::<Vec<_>>() != reconciliation.expected_queue
        {
            return Ok(false);
        }
        let Some(queued) = self.mutations.get(&id) else {
            return Ok(false);
        };
        if !claim_matches(&queued.mutation, &claim) {
            return Ok(false);
        }
        for replacement in &reconciliation.replacements {
            if replacement.owner == id || !self.mutations.contains_key(&replacement.owner) {
                return Ok(false);
            }
        }
        self.mutations.remove(&id);
        for key in reconciliation.affected_keys {
            self.optimistic_projections.remove(&key);
        }
        for replacement in reconciliation.replacements {
            self.optimistic_projections
                .insert(replacement.state.record_key().clone(), replacement);
        }
        Ok(true)
    }

    async fn clear(&mut self) -> Result<(), Self::Error> {
        self.records.clear();
        self.search_documents.clear();
        self.projections.clear();
        self.optimistic_projections.clear();
        self.mutations.clear();
        self.calendar_ranges.clear();
        self.calendar_coverage.clear();
        self.calendar_sync = CalendarSyncState::default();
        self.channel = channel_timeline::InMemoryChannels::default();
        self.sync_lanes.clear();
        self.sync_members.clear();
        Ok(())
    }

    async fn reset_with_records(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> Result<(), Self::Error> {
        self.clear().await?;
        self.put_batch_with_projections(entries, projections).await
    }
}

impl PredicateIndexStorage for InMemoryStorage {
    async fn reconcile_predicate_index(
        &self,
        query: &predicate_index::ValidatedIndexQuery,
        baseline: &[PredicateBaselineEntry],
    ) -> Result<PredicateReconciliation, Self::Error> {
        let present = |key: &PredicateRecordKey| {
            self.records
                .contains_key(&EntityKey(key.as_str().to_owned().into()))
        };
        let membership = |key: &PredicateRecordKey| {
            predicate_membership(
                query,
                self.projections.get(key),
                self.optimistic_projections.get(key),
                present(key),
            )
        };
        let keys: HashSet<_> = self
            .projections
            .keys()
            .chain(self.optimistic_projections.keys())
            .collect();
        let documents = keys
            .into_iter()
            .filter_map(|key| {
                if !matches!(membership(key), PredicateMembership::Match(_)) {
                    return None;
                }
                match self.optimistic_projections.get(key) {
                    Some(projection) => match &projection.state {
                        predicate_index::OptimisticProjectionState::Complete(document) => {
                            Some(document.clone())
                        }
                        _ => None,
                    },
                    None => match self.projections.get(key) {
                        Some(ProjectionState::Complete(document)) => Some(document.clone()),
                        _ => None,
                    },
                }
            })
            .collect::<Vec<_>>();
        Ok(reconcile_predicate_baseline(
            query,
            baseline,
            baseline.iter().map(|entry| membership(&entry.record_key)),
            evaluate_reference(query, &documents),
            self.optimistic_projections.iter().any(|(key, shadow)| {
                query.includes_scope(shadow.state.profile(), shadow.state.partition())
                    || self.projections.get(key).is_some_and(|authority| {
                        query.includes_scope(authority.profile(), authority.partition())
                    })
            }),
        ))
    }

    async fn delete_batch_with_projections(
        &mut self,
        keys: &[EntityKey<'static>],
        projection_keys: &[PredicateRecordKey],
    ) -> Result<(), Self::Error> {
        self.delete_batch_with_projection_changes(
            keys,
            projection_keys
                .iter()
                .cloned()
                .map(ProjectionMutation::Delete)
                .collect(),
        )
        .await
    }

    async fn delete_batch_with_projection_changes(
        &mut self,
        keys: &[EntityKey<'static>],
        projections: Vec<ProjectionMutation>,
    ) -> Result<(), Self::Error> {
        self.delete_batch(keys).await?;
        self.put_batch_with_projections(Vec::new(), projections)
            .await
    }

    async fn query_predicate_index(
        &self,
        query: &predicate_index::ValidatedIndexQuery,
    ) -> Result<PredicateQueryResult, Self::Error> {
        let descriptor = query.as_query();
        let queried_partitions = descriptor
            .partitions
            .iter()
            .map(|partition| &partition.partition)
            .collect::<HashSet<_>>();
        if self.projections.iter().any(|(key, projection)| {
            !self.optimistic_projections.contains_key(key)
                && projection.profile() == &descriptor.profile
                && queried_partitions.contains(projection.partition())
                && matches!(projection, ProjectionState::Incomplete { .. })
        }) {
            return Ok(PredicateQueryResult::Incomplete);
        }

        let mut has_relevant_shadow = false;
        for (key, projection) in &self.optimistic_projections {
            let current_scope = projection.state.profile() == &descriptor.profile
                && queried_partitions.contains(projection.state.partition());
            let shadows_queried_authority = self.projections.get(key).is_some_and(|authority| {
                authority.profile() == &descriptor.profile
                    && queried_partitions.contains(authority.partition())
            });
            if !current_scope && !shadows_queried_authority {
                continue;
            }
            has_relevant_shadow = true;
            if current_scope
                && matches!(
                    projection.state,
                    predicate_index::OptimisticProjectionState::Incomplete { .. }
                )
            {
                return Ok(PredicateQueryResult::Incomplete);
            }
            if current_scope
                && query
                    .dependent_attributes(projection.state.partition())
                    .iter()
                    .any(|attribute| projection.uncertainty.affects(attribute))
            {
                return Ok(PredicateQueryResult::Incomplete);
            }
        }

        let documents = self
            .projections
            .iter()
            .filter(|(key, _)| !self.optimistic_projections.contains_key(*key))
            .filter_map(|(_, projection)| match projection {
                ProjectionState::Complete(document) => Some(document.clone()),
                ProjectionState::Incomplete { .. } => None,
            })
            .chain(
                self.optimistic_projections
                    .values()
                    .filter_map(|projection| match &projection.state {
                        predicate_index::OptimisticProjectionState::Complete(document) => {
                            Some(document.clone())
                        }
                        predicate_index::OptimisticProjectionState::Deleted { .. }
                        | predicate_index::OptimisticProjectionState::Incomplete { .. } => None,
                    }),
            )
            .collect::<Vec<IndexDocument>>();
        let keys = evaluate_reference(query, &documents)
            .into_iter()
            .map(|hit| hit.record_key)
            .collect();
        Ok(if has_relevant_shadow {
            PredicateQueryResult::Optimistic(keys)
        } else {
            PredicateQueryResult::Complete(keys)
        })
    }
}

fn apply_in_memory_projection_mutations(
    projections: &mut HashMap<PredicateRecordKey, ProjectionState>,
    mutations: Vec<ProjectionMutation>,
) {
    apply_authoritative_projection_mutations(projections, &mutations);
}

fn claim_matches(mutation: &crate::queue::StoredMutation, claim: &MutationClaimToken) -> bool {
    mutation.lease_owner.as_deref() == Some(&claim.owner)
        && mutation.lease_generation == claim.generation
}
