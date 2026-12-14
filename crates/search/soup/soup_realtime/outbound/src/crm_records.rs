//! Carry a CRM record's field edits, archive and restore to the people who
//! can see it.

#[cfg(test)]
mod test;

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crm_core::record_changes::{ChangedRecord, RecordChanges, RecordViewers};
use entity_kind::{Entity, EntityType};
use futures::{StreamExt as _, stream};
use macro_user_id::user_id::MacroUserIdStr;
use soup_realtime_core::models::{Patch, SoupRealtimePatch};
use soup_realtime_core::ports::{SoupRealtimeService, UserAccessExpander};
use tokio_util::task::TaskTracker;
use tracing::Instrument as _;

/// Records per `notify_users` call when an archive, restore or visibility
/// change patches a company and its people, a deletion the people it left, or
/// creates the records they made: each record takes up to two patches, and the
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
    created: Arc<Mutex<CreatedQueue>>,
}

impl<S, A> SoupCrmRecordChanges<S, A> {
    /// Publish through `soup`, read viewers through `access`, on tasks
    /// tracked by `tasks`.
    pub fn new(soup: Arc<S>, access: Arc<A>, tasks: TaskTracker) -> Self {
        Self {
            soup,
            access,
            tasks,
            created: Arc::default(),
        }
    }
}

/// Creates waiting for the publish of earlier ones. One task publishes them
/// at a time, so the records an import makes while a publish is in flight go
/// out together in the next, one audience read for up to
/// [`VISIBILITY_RECORDS_PER_BATCH`] of them, while a lone create goes out at
/// once.
#[derive(Default)]
struct CreatedQueue {
    /// Each waiting create's records, with its span.
    waiting: VecDeque<(Vec<ChangedRecord>, tracing::Span)>,
    /// Whether a task is publishing.
    publishing: bool,
}

fn lock(queue: &Mutex<CreatedQueue>) -> MutexGuard<'_, CreatedQueue> {
    queue.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Lets the next create start a publisher when this one stops early (a panic,
/// or its task dropped), instead of queueing behind it forever. A publisher
/// that finishes says so itself, in the same lock as its last look at the
/// queue, and sets `finished`.
struct PublisherGone {
    queue: Arc<Mutex<CreatedQueue>>,
    finished: bool,
}

impl Drop for PublisherGone {
    fn drop(&mut self) {
        if !self.finished {
            lock(&self.queue).publishing = false;
        }
    }
}

/// Publish the waiting creates, a batch at a time, until none wait.
async fn publish_created<S: SoupRealtimeService>(soup: Arc<S>, queue: Arc<Mutex<CreatedQueue>>) {
    let mut gone = PublisherGone {
        queue: Arc::clone(&queue),
        finished: false,
    };
    loop {
        let round = {
            let mut queue = lock(&queue);
            let mut records = 0;
            let fit = queue
                .waiting
                .iter()
                .take_while(|(made, _)| {
                    records += made.len();
                    records <= VISIBILITY_RECORDS_PER_BATCH
                })
                .count()
                .max(1)
                .min(queue.waiting.len());
            let round = queue.waiting.drain(..fit).collect::<Vec<_>>();
            if round.is_empty() {
                queue.publishing = false;
                gone.finished = true;
                return;
            }
            round
        };
        publish_round(soup.as_ref(), round).await;
    }
}

/// Patch the records of `round`'s creates for whoever sees them now, under
/// the first create's span, which the others link to, and record on each
/// create's span the batch that carried it.
async fn publish_round<S: SoupRealtimeService>(
    soup: &S,
    round: Vec<(Vec<ChangedRecord>, tracing::Span)>,
) {
    let Some((_, first)) = round.first() else {
        return;
    };
    let first = first.clone();
    for (_, span) in round.iter().skip(1) {
        span.follows_from(&first);
    }
    let records = round
        .iter()
        .flat_map(|(made, _)| made.iter().copied())
        .collect::<Vec<_>>();
    let mut publish_count = 0;
    let mut outcome = "published";
    for batch in records.chunks(VISIBILITY_RECORDS_PER_BATCH) {
        let patches = batch
            .iter()
            .map(|record| SoupRealtimePatch::for_entity(Patch::Updated(record_entity(*record))))
            .collect();
        match soup.notify_users(patches).instrument(first.clone()).await {
            Ok(delivery) => publish_count += delivery.publish_count,
            Err(error) => {
                first.in_scope(|| {
                    tracing::warn!(error = ?error, "failed to tell new CRM records' viewers of them");
                });
                outcome = "failed";
                break;
            }
        }
    }
    for (_, span) in &round {
        span.record("crm.batch_record_count", records.len());
        span.record("publish_count", publish_count);
        span.record("outcome", outcome);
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

    fn records_changed(&self, records: Vec<ChangedRecord>) {
        if records.is_empty() {
            return;
        }
        let span = tracing::info_span!(
            "crm.records_changed.soup_patch",
            crm.record_count = records.len(),
            publish_count = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        self.publish_in_batches(records, span, |_| None);
    }

    fn records_created(&self, records: Vec<ChangedRecord>) {
        let Some(first) = records.first().copied().map(record_entity) else {
            return;
        };
        let companies = records
            .iter()
            .filter(|record| matches!(record, ChangedRecord::Company(_)))
            .count();
        let span = tracing::info_span!(
            "crm.records_created.soup_patch",
            crm.record_type = %first.entity_type,
            crm.record_id = %first.entity_id,
            crm.record_count = records.len(),
            crm.company_count = companies,
            crm.contact_count = records.len() - companies,
            crm.batch_record_count = tracing::field::Empty,
            publish_count = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        {
            let mut queue = lock(&self.created);
            queue.waiting.push_back((records, span));
            if std::mem::replace(&mut queue.publishing, true) {
                return;
            }
        }
        self.tasks.spawn(publish_created(
            Arc::clone(&self.soup),
            Arc::clone(&self.created),
        ));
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
        let former_viewer_count = viewers_before
            .iter()
            .map(|viewers| viewers.users.len())
            .sum::<usize>();
        let mut before = viewers_before
            .into_iter()
            .map(|viewers| (viewers.record, viewers.users))
            .collect::<HashMap<_, _>>();
        self.publish_visibility(records, former_viewer_count, move |record| {
            before
                .remove(&record)
                .filter(|users| !users.is_empty())
                .map(|users| {
                    SoupRealtimePatch::only_for_former_accessors(
                        Patch::Deleted(record_entity(record)),
                        users,
                    )
                })
        });
    }

    fn company_visibility_changed(
        &self,
        company: uuid::Uuid,
        people: Vec<uuid::Uuid>,
        viewers_before: Vec<MacroUserIdStr<'static>>,
    ) {
        let records = std::iter::once(ChangedRecord::Company(company))
            .chain(people.into_iter().map(ChangedRecord::Contact))
            .collect();
        let parent = record_entity(ChangedRecord::Company(company));
        self.publish_visibility(records, viewers_before.len(), move |record| {
            (!viewers_before.is_empty()).then(|| {
                SoupRealtimePatch::only_for_former_accessors_of(
                    Patch::Deleted(record_entity(record)),
                    viewers_before.clone(),
                    parent.clone(),
                )
            })
        });
    }
}

impl<S: SoupRealtimeService, A> SoupCrmRecordChanges<S, A> {
    /// Patch `records` for whoever sees them now, after the `Deleted` that
    /// `dropped` makes for those who no longer do, in batches off the
    /// caller's task.
    fn publish_visibility(
        &self,
        records: Vec<ChangedRecord>,
        former_viewer_count: usize,
        dropped: impl FnMut(ChangedRecord) -> Option<SoupRealtimePatch> + Send + 'static,
    ) {
        let Some(first) = records.first().copied().map(record_entity) else {
            return;
        };
        let span = tracing::info_span!(
            "crm.record_visibility_changed.soup_patch",
            crm.record_type = %first.entity_type,
            crm.record_id = %first.entity_id,
            crm.record_count = records.len(),
            former_viewer_count,
            publish_count = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        self.publish_in_batches(records, span, dropped);
    }

    /// Patch `records` for whoever sees them now, after the `Deleted` that
    /// `dropped` makes for those who no longer do, in batches on a task in
    /// `span`, which records the publish count and outcome.
    fn publish_in_batches(
        &self,
        records: Vec<ChangedRecord>,
        span: tracing::Span,
        mut dropped: impl FnMut(ChangedRecord) -> Option<SoupRealtimePatch> + Send + 'static,
    ) {
        let soup = Arc::clone(&self.soup);
        self.tasks.spawn(
            async move {
                let span = tracing::Span::current();
                let mut publish_count = 0;
                for batch in records.chunks(VISIBILITY_RECORDS_PER_BATCH) {
                    let mut patches = Vec::with_capacity(batch.len() * 2);
                    for record in batch {
                        patches.extend(dropped(*record));
                        patches.push(SoupRealtimePatch::for_entity(Patch::Updated(
                            record_entity(*record),
                        )));
                    }
                    match soup.notify_users(patches).await {
                        Ok(delivery) => publish_count += delivery.publish_count,
                        Err(error) => {
                            tracing::warn!(error = ?error, "failed to tell CRM records' viewers of a change");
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
