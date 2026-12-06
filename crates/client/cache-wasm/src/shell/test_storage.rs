use cache_core::calendar::{
    CalendarCommit, CalendarCommitOutcome, CalendarRangeRequest, CalendarRangeSnapshot,
    CalendarRangeStorage,
};
use cache_core::channel_timeline::{
    ChannelEviction, ChannelEvictionOutcome, ChannelTimelineRequest, ChannelTimelineSnapshot,
    ChannelTimelineStats, ChannelTimelineStorage,
};
use cache_core::predicate::{
    OptimisticShadowReconciliation, OptimisticUpsertReconciliation, PredicateIndexStorage,
    PredicateQueryResult, ProjectionMutation, ProjectionState,
};
use cache_core::queue::{
    ClaimedMutation, MutationClaimRequest, MutationClaimToken, MutationId, MutationUpsertResult,
    NewQueuedMutation, QueuedMutation,
};
use cache_core::search::{
    SearchCursor, SearchDocument, SearchDocumentRef, SearchProfile, SearchQuery,
};
use cache_core::store::{QueueDiagnostics, Storage, SyncStorage};
use cache_core::value::{EntityKey, Record};
use cache_turso::{PhysicalResetReason, TursoStorage, TursoStorageError};
use predicate_index::{EffectiveOptimisticProjection, RecordKey, ValidatedIndexQuery};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

#[derive(Clone, Copy)]
pub(super) enum TestStorageFault {
    GetBatch = 1,
    ClaimNextMutation = 2,
    ReconcilePredicateIndex = 3,
    LoadProjectionStates = 4,
    LoadOptimisticProjections = 5,
}

pub(super) struct BrowserStorage {
    inner: TursoStorage,
    fault: AtomicU8,
    /// Set once a fault fires: like a Turso file that latched a reset, the
    /// storage then reports no write position.
    failed: AtomicBool,
}

impl BrowserStorage {
    pub(super) fn new(inner: TursoStorage) -> Self {
        Self {
            inner,
            fault: AtomicU8::new(0),
            failed: AtomicBool::new(false),
        }
    }

    pub(super) fn into_inner(self) -> TursoStorage {
        self.inner
    }

    pub(super) fn inner(&self) -> &TursoStorage {
        &self.inner
    }

    pub(super) fn arm(&self, fault: TestStorageFault) {
        self.fault.store(fault as u8, Ordering::Release);
    }

    fn take(&self, fault: TestStorageFault) -> Result<(), TursoStorageError> {
        if self
            .fault
            .compare_exchange(fault as u8, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            self.failed.store(true, Ordering::Release);
            Err(TursoStorageError::PhysicalResetRequired(
                PhysicalResetReason::Codec,
            ))
        } else {
            Ok(())
        }
    }
}

impl Storage for BrowserStorage {
    type Error = TursoStorageError;

    fn write_position(&self) -> Option<cache_core::store::WritePosition> {
        if self.failed.load(Ordering::Acquire) {
            return None;
        }
        self.inner.write_position()
    }

    async fn record_keys(
        &self,
        typename: &str,
        after_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<EntityKey<'static>>, Self::Error> {
        self.inner.record_keys(typename, after_id, limit).await
    }

    async fn projection_keys(
        &self,
        typename: &str,
        after_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<EntityKey<'static>>, Self::Error> {
        self.inner.projection_keys(typename, after_id, limit).await
    }

    async fn scan_contact_records(
        &self,
        after: Option<&str>,
        limit: usize,
        visit: impl FnMut(&EntityKey<'_>, &Record),
    ) -> Result<Option<String>, Self::Error> {
        self.inner.scan_contact_records(after, limit, visit).await
    }

    async fn read_people_sql(
        &self,
        viewer: &str,
        plan: &cache_core::people::sql::PeopleSqlPlan,
    ) -> Result<cache_core::people::sql::PeopleSqlResult, Self::Error> {
        self.inner.read_people_sql(viewer, plan).await
    }

    async fn get_batch(&self, keys: &[EntityKey<'_>]) -> Result<Vec<Option<Record>>, Self::Error> {
        self.take(TestStorageFault::GetBatch)?;
        self.inner.get_batch(keys).await
    }

    async fn put_batch(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
    ) -> Result<(), Self::Error> {
        self.inner.put_batch(entries).await
    }

    async fn put_batch_durable(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
    ) -> Result<(), Self::Error> {
        self.inner.put_batch_durable(entries).await
    }

    async fn put_batch_with_projections(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> Result<(), Self::Error> {
        self.inner
            .put_batch_with_projections(entries, projections)
            .await
    }

    async fn load_channel_guard(
        &self,
        query: &cache_core::channel_timeline::ChannelGuardQuery,
    ) -> Result<cache_core::channel_timeline::ChannelGuard, Self::Error> {
        self.inner.load_channel_guard(query).await
    }

    async fn load_channel_entries(
        &self,
        channel_id: &str,
        entries: cache_core::channel_timeline::ChannelEntries<'_>,
    ) -> Result<Vec<EntityKey<'static>>, Self::Error> {
        self.inner.load_channel_entries(channel_id, entries).await
    }

    async fn put_channel_records(
        &mut self,
        entries: &[(EntityKey<'static>, Record)],
        projections: Vec<ProjectionMutation>,
        channel: &cache_core::channel_timeline::ChannelWrite,
    ) -> Result<(), Self::Error> {
        self.inner
            .put_channel_records(entries, projections, channel)
            .await
    }

    async fn delete_batch(&mut self, keys: &[EntityKey<'static>]) -> Result<(), Self::Error> {
        self.inner.delete_batch(keys).await
    }

    async fn visit_search_documents(
        &self,
        profile: SearchProfile,
        bucket: &str,
        query: &SearchQuery,
        visit: impl FnMut(SearchDocumentRef<'_>),
    ) -> Result<(), Self::Error> {
        self.inner
            .visit_search_documents(profile, bucket, query, visit)
            .await
    }

    async fn visit_name_search(
        &self,
        read: &mut cache_core::people::name_search::reader::NameSearchRead<'_>,
    ) -> Result<(), Self::Error> {
        self.inner.visit_name_search(read).await
    }

    async fn visit_contact_records(
        &self,
        query: &SearchQuery,
        visit: impl FnMut(&EntityKey<'_>, &Record),
    ) -> Result<(), Self::Error> {
        self.inner.visit_contact_records(query, visit).await
    }

    async fn browse_search_documents(
        &self,
        profile: SearchProfile,
        bucket: &str,
        after: Option<&SearchCursor>,
        limit: usize,
    ) -> Result<Vec<SearchDocument>, Self::Error> {
        self.inner
            .browse_search_documents(profile, bucket, after, limit)
            .await
    }

    async fn upsert_mutation_with_shadow(
        &mut self,
        entry: NewQueuedMutation,
        now_ms: i64,
        reconciliation: OptimisticUpsertReconciliation,
    ) -> Result<MutationUpsertResult, Self::Error> {
        self.inner
            .upsert_mutation_with_shadow(entry, now_ms, reconciliation)
            .await
    }

    async fn load_projection_states(
        &self,
        keys: &[RecordKey],
    ) -> Result<Vec<Option<ProjectionState>>, Self::Error> {
        self.take(TestStorageFault::LoadProjectionStates)?;
        self.inner.load_projection_states(keys).await
    }

    async fn load_optimistic_projections(
        &self,
        keys: &[RecordKey],
    ) -> Result<Vec<Option<EffectiveOptimisticProjection>>, Self::Error> {
        self.take(TestStorageFault::LoadOptimisticProjections)?;
        self.inner.load_optimistic_projections(keys).await
    }

    async fn replace_optimistic_layers(
        &mut self,
        layers: &[(
            cache_core::queue::MutationId,
            cache_core::queue::PersistedOptimisticLayer,
        )],
        affected_projection_keys: &[predicate_index::RecordKey],
        projections: &[predicate_index::EffectiveOptimisticProjection],
    ) -> Result<(), Self::Error> {
        self.inner
            .replace_optimistic_layers(layers, affected_projection_keys, projections)
            .await
    }

    async fn load_mutation_queue(&self) -> Result<Vec<QueuedMutation>, Self::Error> {
        self.inner.load_mutation_queue().await
    }

    async fn queue_diagnostics(&self) -> Result<QueueDiagnostics, Self::Error> {
        self.inner.queue_diagnostics().await
    }

    async fn claim_next_mutation(
        &mut self,
        request: MutationClaimRequest,
    ) -> Result<Option<ClaimedMutation>, Self::Error> {
        self.take(TestStorageFault::ClaimNextMutation)?;
        self.inner.claim_next_mutation(request).await
    }

    async fn defer_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        next_attempt_at_ms: i64,
        error: String,
        server_failure: bool,
    ) -> Result<bool, Self::Error> {
        self.inner
            .defer_mutation(id, claim, next_attempt_at_ms, error, server_failure)
            .await
    }

    async fn complete_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        entries: Vec<(EntityKey<'static>, Record)>,
    ) -> Result<bool, Self::Error> {
        self.inner.complete_mutation(id, claim, entries).await
    }

    async fn complete_mutation_with_projections(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> Result<bool, Self::Error> {
        self.inner
            .complete_mutation_with_projections(id, claim, entries, projections)
            .await
    }

    async fn complete_mutation_with_shadow(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
        reconciliation: OptimisticShadowReconciliation,
        channel: &cache_core::channel_timeline::ChannelWrite,
    ) -> Result<bool, Self::Error> {
        self.inner
            .complete_mutation_with_shadow(id, claim, entries, projections, reconciliation, channel)
            .await
    }

    async fn discard_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
    ) -> Result<bool, Self::Error> {
        self.inner.discard_mutation(id, claim).await
    }

    async fn discard_mutation_with_shadow(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        reconciliation: OptimisticShadowReconciliation,
    ) -> Result<bool, Self::Error> {
        self.inner
            .discard_mutation_with_shadow(id, claim, reconciliation)
            .await
    }

    async fn clear(&mut self) -> Result<(), Self::Error> {
        self.inner.clear().await
    }

    async fn reset_with_records(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> Result<(), Self::Error> {
        self.inner.reset_with_records(entries, projections).await
    }
}

impl PredicateIndexStorage for BrowserStorage {
    async fn reconcile_predicate_index(
        &self,
        query: &ValidatedIndexQuery,
        baseline: &[cache_core::predicate::reconciliation::PredicateBaselineEntry],
    ) -> Result<cache_core::predicate::reconciliation::PredicateReconciliation, Self::Error> {
        self.take(TestStorageFault::ReconcilePredicateIndex)?;
        self.inner.reconcile_predicate_index(query, baseline).await
    }

    async fn delete_batch_with_projections(
        &mut self,
        keys: &[EntityKey<'static>],
        projection_keys: &[RecordKey],
    ) -> Result<(), Self::Error> {
        self.inner
            .delete_batch_with_projections(keys, projection_keys)
            .await
    }

    async fn delete_batch_with_projection_changes(
        &mut self,
        keys: &[EntityKey<'static>],
        projections: Vec<ProjectionMutation>,
    ) -> Result<(), Self::Error> {
        self.inner
            .delete_batch_with_projection_changes(keys, projections)
            .await
    }

    async fn query_predicate_index(
        &self,
        query: &ValidatedIndexQuery,
    ) -> Result<PredicateQueryResult, Self::Error> {
        self.inner.query_predicate_index(query).await
    }

    fn backfilling(&self, attribute: &predicate_index::Token) -> bool {
        self.inner.backfilling(attribute)
    }

    fn finish_backfill(&self, attribute: &predicate_index::Token) -> Result<u64, Self::Error> {
        self.inner.finish_backfill(attribute)
    }
}

impl CalendarRangeStorage for BrowserStorage {
    async fn query_calendar_ranges(
        &self,
        request: &CalendarRangeRequest,
    ) -> Result<CalendarRangeSnapshot, Self::Error> {
        self.inner.query_calendar_ranges(request).await
    }

    async fn calendar_commit(
        &mut self,
        commit: &CalendarCommit,
    ) -> Result<CalendarCommitOutcome, Self::Error> {
        self.inner.calendar_commit(commit).await
    }

    async fn load_calendar_coverage(
        &self,
    ) -> Result<Vec<cache_core::calendar::CalendarSpan>, Self::Error> {
        self.inner.load_calendar_coverage().await
    }
}

impl SyncStorage for BrowserStorage {
    async fn load_sync_lanes(&self) -> Result<Vec<cache_core::sync::SyncLaneRow>, Self::Error> {
        self.inner.load_sync_lanes().await
    }

    async fn save_sync_lane(
        &mut self,
        row: cache_core::sync::SyncLaneRow,
        members: Vec<EntityKey<'static>>,
    ) -> Result<(), Self::Error> {
        self.inner.save_sync_lane(row, members).await
    }

    async fn write_sync_page(
        &mut self,
        records: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
        lane: cache_core::sync::SyncLaneRow,
        members: Vec<EntityKey<'static>>,
    ) -> Result<(), Self::Error> {
        self.inner
            .write_sync_page(records, projections, lane, members)
            .await
    }

    async fn load_sync_members(
        &self,
        lanes: &[String],
    ) -> Result<Vec<EntityKey<'static>>, Self::Error> {
        self.inner.load_sync_members(lanes).await
    }

    async fn put_batch_forgetting_sync(
        &mut self,
        records: Vec<(EntityKey<'static>, Record)>,
    ) -> Result<(), Self::Error> {
        self.inner.put_batch_forgetting_sync(records).await
    }
}

impl ChannelTimelineStorage for BrowserStorage {
    async fn query_channel_timeline(
        &self,
        request: &ChannelTimelineRequest,
        pending: usize,
    ) -> Result<ChannelTimelineSnapshot, Self::Error> {
        self.inner.query_channel_timeline(request, pending).await
    }

    async fn channel_timeline_evict(
        &mut self,
        eviction: &ChannelEviction,
        kept: &std::collections::BTreeSet<String>,
    ) -> Result<ChannelEvictionOutcome, Self::Error> {
        self.inner.channel_timeline_evict(eviction, kept).await
    }

    async fn channel_timeline_stats(&self) -> Result<ChannelTimelineStats, Self::Error> {
        self.inner.channel_timeline_stats().await
    }
}
