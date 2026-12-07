//! Writing a hydrate or calendar page and its lane state.

use super::{PageContent, SyncApplied, SyncHooks, SyncPageWrite, SyncStateError, SyncWriteError};
use crate::calendar::CalendarRangeStorage;
use crate::channel_timeline::is_channel_entry;
use crate::engine::{
    Engine, EngineError, HydrationWriteResult, NetworkWrite, WriteResult, live_query,
};
use crate::normalize::RecordUpdates;
use crate::predicate::{PredicateIndexStorage, ProjectionMutation};
use crate::search::{collect_search_changes, snapshot_search_fields};
use crate::store::SyncStorage;
use crate::sync::{
    LaneDeclaration, StoredSyncLane, SyncLaneKind, SyncLaneRow, SyncRun, lowest_watermark,
};
use crate::value::EntityKey;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// What a page writes besides its records, in the same transaction.
struct PageWrite {
    projections: Vec<ProjectionMutation>,
    /// The lane's saved state after the page.
    row: SyncLaneRow,
    /// Keys to add to the lane's members.
    members: Vec<EntityKey<'static>>,
}

/// Advances `stored` past one written page and returns the members it adds:
/// its keys, on a lane a membership listing reads.
///
/// The server sends `resume: null` whenever no further page of the lane
/// follows in this stream (done, capped, or failed), and on lanes that never
/// resume. Only `laneDone` clears the checkpoint, so an interrupted pass
/// resumes from its last good page.
fn advance_lane(
    stored: &mut StoredSyncLane,
    kind: &SyncLaneKind,
    page: &mut PageContent,
) -> Vec<EntityKey<'static>> {
    stored.state.pages += 1;
    stored.state.items += page.item_count;
    if let Some(resume) = page.resume.take() {
        stored.state.resume = Some(resume);
    }
    match kind {
        SyncLaneKind::Calendar { .. } => {
            stored.pending_watermark = lowest_watermark([
                stored.pending_watermark.as_slice(),
                page.watermark.as_slice(),
            ]);
            Vec::new()
        }
        SyncLaneKind::Hydrate { members: true } | SyncLaneKind::Membership { .. } => {
            std::mem::take(&mut page.keys)
        }
        SyncLaneKind::Hydrate { members: false } => Vec::new(),
    }
}

impl<S> Engine<S>
where
    S: SyncStorage + CalendarRangeStorage + PredicateIndexStorage,
{
    /// Writes a hydrate or calendar page with its lane's state. A page whose
    /// lane document or data the cache cannot normalize refuses its lane.
    /// Records an edit fenced keep what it wrote ([`super::SyncFence`]).
    pub(super) async fn sync_write_lane_page<H: SyncHooks<S>>(
        &mut self,
        run: &mut SyncRun,
        hooks: &H,
        declaration: &LaneDeclaration,
        mut page: PageContent,
    ) -> Result<SyncApplied, SyncWriteError<S::Error, H::Error>> {
        let started = hooks.monotonic_ms();
        let lane = run.lane_mut(&declaration.lane)?;
        let operation = match lane.operation() {
            Ok(operation) => operation,
            Err(error) => {
                lane.refuse(format!("page has an unusable lane document: {error}"));
                return Ok(SyncApplied::Recorded);
            }
        };
        let query = Arc::clone(&lane.query);
        let mut updates = match crate::normalize::normalize(
            &self.schema,
            &operation,
            &page.variables,
            &page.data,
        ) {
            Ok(updates) => updates,
            Err(error) => {
                lane.refuse(format!("page does not normalize: {error}"));
                return Ok(SyncApplied::Recorded);
            }
        };
        let fenced = updates
            .keys()
            .filter(|key| self.sync_fence.holds(key))
            .cloned()
            .collect::<BTreeSet<_>>();
        updates.retain(|key, _| !fenced.contains(key));
        let write = SyncPageWrite {
            query: &query,
            operation_name: Some(&declaration.operation_name),
            variables: &page.variables,
            data: &page.data,
            identity: &page.identity,
            operation: &operation,
            updates: &updates,
        };
        let mut projections = hooks
            .page_projections(self, write)
            .await
            .map_err(SyncWriteError::Hooks)?;
        projections.retain(|mutation| {
            !fenced
                .iter()
                .any(|key| key.as_ref() == mutation.record_key().as_str())
        });

        let mut stored = run.stored_lane(declaration);
        let members = advance_lane(&mut stored, &declaration.kind, &mut page);
        let write = PageWrite {
            projections,
            row: stored.encode()?,
            members,
        };
        // Channel entries take the general write, whose admission compares
        // their sequences with what is held; the fast path would merge an
        // older read over a newer one.
        let carries_channel = updates.keys().any(is_channel_entry);
        let result = if carries_channel || self.sync_page_needs_general_write().await? {
            let input = NetworkWrite {
                query: &query,
                operation_name: Some(&declaration.operation_name),
                variables: &page.variables,
                data: &page.data,
                identity: Some(&page.identity),
                channel: None,
            };
            self.sync_write_page_general(input, &fenced, write).await?
        } else {
            self.sync_write_page(&page.identity, updates, write).await?
        };
        run.saved.insert(declaration.lane.clone(), stored);

        let lane = run.lane_mut(&declaration.lane)?;
        lane.pages += 1;
        lane.items += page.item_count;
        lane.write_ms += super::elapsed(hooks, started);
        Ok(SyncApplied::Hydrated {
            lane: declaration.lane.clone(),
            result,
        })
    }

    /// Whether pending optimistic layers make the page take the general
    /// network write, which composes them.
    async fn sync_page_needs_general_write(&mut self) -> Result<bool, EngineError<S::Error>> {
        self.ensure_revision_can_advance()?;
        self.hydrate_optimistic().await?;
        Ok(!self.optimistic.is_empty())
    }

    /// The page through the general network write, then its lane state.
    async fn sync_write_page_general(
        &mut self,
        input: NetworkWrite<'_>,
        fenced: &BTreeSet<EntityKey<'static>>,
        write: PageWrite,
    ) -> Result<HydrationWriteResult, SyncStateError<S::Error>> {
        let mut normalized = self.normalize_network(None, input)?;
        normalized
            .result
            .updates
            .retain(|key, _| !fenced.contains(key));
        let result = self
            .hydrate_normalized_query(input, normalized, write.projections)
            .await?;
        self.storage
            .save_sync_lane(write.row, write.members)
            .await
            .map_err(EngineError::Storage)?;
        Ok(result)
    }

    /// Writes one page and its lane state in one storage transaction, doing
    /// only what a background page needs. Records still merge with what is
    /// cached (screen loads write the same keys), the viewer keeps neither
    /// its page wrappers nor its channel reads, as in the general write, and
    /// projections and live queries see the write like any authoritative
    /// one. Left out, because
    /// hosts publish a sync page only as "hydrated" with its revision and
    /// search buckets: the response projection, field changes, viewer
    /// fields, dependency fan-out, and new hot-tier entries (a background
    /// fill would evict the records open screens use; entries already hot are
    /// refreshed). `sync_page_needs_general_write` said no layers compose and
    /// the page carries no channel entry.
    async fn sync_write_page(
        &mut self,
        identity: &str,
        mut updates: RecordUpdates,
        write: PageWrite,
    ) -> Result<HydrationWriteResult, EngineError<S::Error>> {
        let PageWrite {
            projections,
            row,
            members,
        } = write;
        // `sync_page` already refused a page for another account.
        if self.current_identity().await?.is_none() {
            self.bind_identity(identity).await?;
        }
        crate::page_retention::omit_channel_reads(&mut updates);
        crate::page_retention::omit_hydration_pages(&mut updates);

        let mut existing: HashMap<EntityKey<'static>, crate::value::Record> = HashMap::new();
        let mut missing = Vec::new();
        for key in updates.keys() {
            match self.hot.peek(key) {
                Some(record) => {
                    existing.insert(key.clone(), record.clone());
                }
                None => missing.push(key.clone()),
            }
        }
        if !missing.is_empty() {
            let fetched = self
                .storage
                .get_batch(&missing)
                .await
                .map_err(EngineError::Storage)?;
            for (key, record) in missing.into_iter().zip(fetched) {
                if let Some(record) = record {
                    existing.insert(key, record);
                }
            }
        }
        let mut changed = BTreeSet::new();
        let mut search_changed_buckets = BTreeSet::new();
        let mut to_persist = Vec::new();
        for (key, update) in updates {
            let merged = match existing.remove(&key) {
                Some(mut record) => {
                    let before = snapshot_search_fields(&key, &record);
                    if !record.merge(update) {
                        continue;
                    }
                    collect_search_changes(
                        &key,
                        before.as_ref(),
                        Some(&record),
                        &mut search_changed_buckets,
                    );
                    record
                }
                None => {
                    collect_search_changes(&key, None, Some(&update), &mut search_changed_buckets);
                    update
                }
            };
            changed.insert(key.clone());
            to_persist.push((key, merged));
        }
        // What must outlive the write: refreshed hot entries.
        let republish = to_persist
            .iter()
            .filter(|(key, _)| self.hot.contains(key))
            .cloned()
            .collect::<Vec<_>>();

        let revision_advanced = if changed.is_empty() {
            self.projection_mutations_change(&projections, None).await?
        } else {
            true
        };
        let projection_keys = projections
            .iter()
            .map(|mutation| mutation.record_key().clone())
            .collect();
        self.storage
            .write_sync_page(to_persist, projections, row, members)
            .await
            .map_err(EngineError::Storage)?;

        let revision = if revision_advanced {
            let revision = self.advance_revision()?;
            self.live_queries.record(
                revision,
                live_query::Changes {
                    records: changed,
                    projections: projection_keys,
                },
            );
            revision
        } else {
            self.revision
        };
        // Publish only after the write succeeded, like every other write.
        for (key, record) in republish {
            self.hot.put(key, record);
        }
        Ok(HydrationWriteResult {
            search_changed_buckets: search_changed_buckets.clone(),
            write_result: WriteResult {
                field_changes: None,
                identity_errors: Vec::new(),
                unwritable_response: None,
                channel: None,
                revision,
                revision_advanced,
                search_changed_buckets: Some(search_changed_buckets),
                changed: BTreeSet::new(),
                affected_ops: BTreeSet::new(),
                reset: false,
                revalidations: Vec::new(),
                mutation_uuid: None,
            },
            data: None,
        })
    }
}
