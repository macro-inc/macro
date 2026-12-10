//! Carry a CRM record's field edits, archive and restore to the people who
//! can see it.

#[cfg(test)]
mod test;

use std::collections::HashMap;
use std::sync::Arc;

use crm_core::record_changes::{ChangedRecord, RecordChanges, RecordViewers};
use entity_kind::{Entity, EntityType};
use futures::{StreamExt as _, stream};
use soup_realtime_core::models::{Patch, SoupRealtimePatch};
use soup_realtime_core::ports::{SoupRealtimeService, UserAccessExpander};
use tokio_util::task::TaskTracker;
use tracing::Instrument as _;

/// Records per `notify_users` call when an archive or restore patches a
/// company and its people: each record takes up to two patches, and the
/// Soup consumer bounds its own batches at 500.
const VISIBILITY_RECORDS_PER_BATCH: usize = 200;

/// Records whose viewers are read at once before an archive: one read each,
/// so a company with many people doesn't hold the archive for one round
/// trip per person.
const VIEWER_READ_CONCURRENCY: usize = 8;

/// Tells a CRM record's current viewers that it changed, as a Soup patch on
/// the record: the patch reaches only those the record's audience names now,
/// and each one's subscription reads the row as them before sending it. Their
/// open lists and records take the new fields from that row.
///
/// Patches go out on tasks tracked by `tasks`, so a write never waits for
/// them and shutdown drains them.
pub struct SoupCrmRecordChanges<S, A> {
    soup: Arc<S>,
    access: Arc<A>,
    tasks: TaskTracker,
}

impl<S, A> SoupCrmRecordChanges<S, A> {
    /// Publish through `soup`, read viewers through `access`, on tasks
    /// tracked by `tasks`.
    pub fn new(soup: Arc<S>, access: Arc<A>, tasks: TaskTracker) -> Self {
        Self {
            soup,
            access,
            tasks,
        }
    }
}

impl<S, A> std::fmt::Debug for SoupCrmRecordChanges<S, A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoupCrmRecordChanges")
            .finish_non_exhaustive()
    }
}

fn record_entity(record: ChangedRecord) -> Entity<'static> {
    match record {
        ChangedRecord::Company(id) => EntityType::CrmCompany.with_entity_string(id.to_string()),
        ChangedRecord::Contact(id) => EntityType::CrmContact.with_entity_string(id.to_string()),
    }
}

#[async_trait::async_trait]
impl<S: SoupRealtimeService, A: UserAccessExpander> RecordChanges for SoupCrmRecordChanges<S, A> {
    fn record_changed(&self, record: ChangedRecord) {
        let entity = record_entity(record);
        let span = tracing::info_span!(
            "crm.record_changed.soup_patch",
            crm.record_type = %entity.entity_type,
            crm.record_id = %entity.entity_id,
            publish_count = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        let soup = Arc::clone(&self.soup);
        self.tasks.spawn(
            async move {
                let patch = SoupRealtimePatch::for_entity(Patch::Updated(entity));
                let span = tracing::Span::current();
                match soup.notify_users(vec![patch]).await {
                    Ok(delivery) => {
                        span.record("publish_count", delivery.publish_count);
                        span.record("outcome", "published");
                    }
                    Err(error) => {
                        tracing::warn!(error = ?error, "failed to tell a CRM record's viewers it changed");
                        span.record("outcome", "failed");
                    }
                }
            }
            .instrument(span),
        );
    }

    #[tracing::instrument(
        name = "crm.record_viewers",
        skip_all,
        fields(crm.record_count = records.len(), viewer_count = tracing::field::Empty)
    )]
    async fn viewers(&self, records: &[ChangedRecord]) -> Vec<RecordViewers> {
        let viewers = stream::iter(records.iter().copied())
            .map(|record| async move {
                match self.access.current_accessors(&record_entity(record)).await {
                    Ok(users) => Some(RecordViewers { record, users }),
                    Err(error) => {
                        tracing::warn!(error = ?error, "failed to read who can see a CRM record");
                        None
                    }
                }
            })
            .buffer_unordered(VIEWER_READ_CONCURRENCY)
            .filter_map(std::future::ready)
            .collect::<Vec<_>>()
            .await;
        tracing::Span::current().record(
            "viewer_count",
            viewers
                .iter()
                .map(|viewers| viewers.users.len())
                .sum::<usize>(),
        );
        viewers
    }

    fn visibility_changed(&self, records: Vec<ChangedRecord>, viewers_before: Vec<RecordViewers>) {
        let Some(first) = records.first().copied().map(record_entity) else {
            return;
        };
        let span = tracing::info_span!(
            "crm.record_visibility_changed.soup_patch",
            crm.record_type = %first.entity_type,
            crm.record_id = %first.entity_id,
            crm.record_count = records.len(),
            former_viewer_count = viewers_before
                .iter()
                .map(|viewers| viewers.users.len())
                .sum::<usize>(),
            publish_count = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        let soup = Arc::clone(&self.soup);
        self.tasks.spawn(
            async move {
                let mut before = viewers_before
                    .into_iter()
                    .map(|viewers| (viewers.record, viewers.users))
                    .collect::<HashMap<_, _>>();
                let span = tracing::Span::current();
                let mut publish_count = 0;
                for batch in records.chunks(VISIBILITY_RECORDS_PER_BATCH) {
                    let mut patches = Vec::with_capacity(batch.len() * 2);
                    for record in batch {
                        let entity = record_entity(*record);
                        if let Some(users) = before.remove(record)
                            && !users.is_empty()
                        {
                            patches.push(SoupRealtimePatch::only_for_former_accessors(
                                Patch::Deleted(entity.clone()),
                                users,
                            ));
                        }
                        patches.push(SoupRealtimePatch::for_entity(Patch::Updated(entity)));
                    }
                    match soup.notify_users(patches).await {
                        Ok(delivery) => publish_count += delivery.publish_count,
                        Err(error) => {
                            tracing::warn!(error = ?error, "failed to tell CRM records' viewers of an archive or restore");
                            span.record("publish_count", publish_count);
                            span.record("outcome", "failed");
                            return;
                        }
                    }
                }
                span.record("publish_count", publish_count);
                span.record("outcome", "published");
            }
            .instrument(span),
        );
    }
}
