//! Repair of calendar events that stay indexed after their `calendar_events`
//! row is deleted.
//!
//! Bulk disconnects, grant capability removals, and inbox cascade deletes used
//! to remove `calendar_events` rows in Postgres without removing their
//! OpenSearch documents, and an upserting backfill cannot delete missing rows.
//! This job walks `calendar_events` index documents in `entity_id` order,
//! checks their `calendar_events` rows on the read replica and confirms misses
//! on the primary, and deletes confirmed orphans in `_bulk` batches. A dry run
//! (the default) counts and logs sample orphan event IDs without deleting them.

use std::{collections::HashSet, num::NonZeroU32, sync::Arc, time::Duration};

use rootcause::Report;
use serde::Deserialize;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tracing::field::Empty;
use uuid::Uuid;

use super::{
    backfill_gate::BackfillGate,
    email_attachment_status::PageSize,
    jobs::{JobId, JobProgress, PageProgress},
    models::{BackfillError, BackfillReceipt},
};

#[cfg(test)]
mod test;

/// Indexed events read per second when the request names no rate.
const DEFAULT_EVENTS_PER_SECOND: NonZeroU32 = NonZeroU32::new(1000).expect("1000 is not zero");

/// Body of `POST /internal/backfill/deleted-calendar-events`.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DeletedCalendarEventRepairRequest {
    /// Count documents whose `calendar_events` row is gone without deleting them.
    pub dry_run: bool,
    /// Start after this event id: the `cursor` of a stopped or failed job.
    pub after_event_id: Option<String>,
    /// Indexed events per page; 500 when omitted.
    pub page_size: Option<PageSize>,
    /// Most indexed events read per second; 1000 when omitted.
    pub events_per_second: Option<NonZeroU32>,
}

impl Default for DeletedCalendarEventRepairRequest {
    fn default() -> Self {
        Self {
            dry_run: true,
            after_event_id: None,
            page_size: None,
            events_per_second: None,
        }
    }
}

/// What a batch of deletes did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CalendarEventDelete {
    pub deleted: usize,
    /// Documents already gone, such as ones a live delete removed first.
    pub not_found: usize,
}

/// Why the index did not apply a batch of deletes.
#[derive(Debug, thiserror::Error)]
pub enum CalendarEventIndexError {
    /// The index refused writes to protect itself (a 429 or a cluster block).
    #[error("{0}")]
    Refused(String),
    /// Some documents of the batch failed to delete; the job stops before
    /// advancing its cursor past them.
    #[error("{0}")]
    ItemsFailed(String),
    #[error("{0:?}")]
    Internal(Report),
}

/// The `calendar_events` search index documents.
pub trait CalendarEventIndex: Send + Sync + 'static {
    /// Up to `limit` indexed event ids whose `entity_id` sorts after
    /// `after_event_id` (or from the first), in `entity_id` order.
    fn page_after(
        &self,
        after_event_id: Option<&str>,
        limit: PageSize,
    ) -> impl Future<Output = Result<Vec<String>, CalendarEventIndexError>> + Send;

    /// Delete these event documents by `_id`.
    fn delete(
        &self,
        event_ids: &[String],
    ) -> impl Future<Output = Result<CalendarEventDelete, CalendarEventIndexError>> + Send;
}

/// Reads of the `calendar_events` table.
pub trait CalendarEventRows: Send + Sync + 'static {
    /// The UUIDs among `event_ids` that still have a `calendar_events` row.
    fn existing_events(
        &self,
        event_ids: &[Uuid],
    ) -> impl Future<Output = Result<HashSet<Uuid>, Report>> + Send;
}

struct FinishedPage {
    last_event_id: String,
    read: usize,
    gone: usize,
    delete: CalendarEventDelete,
}

/// The repair job. `replica` answers the lookup of every page; `primary`
/// confirms each event the replica does not have before it is deleted or
/// counted, so a lagging replica cannot remove a newly created event.
pub struct DeletedCalendarEventRepair<I, R> {
    index: I,
    replica: R,
    primary: R,
    gate: BackfillGate,
}

impl<I: CalendarEventIndex, R: CalendarEventRows> DeletedCalendarEventRepair<I, R> {
    pub fn new(index: I, replica: R, primary: R, gate: BackfillGate) -> Self {
        Self {
            index,
            replica,
            primary,
            gate,
        }
    }

    pub async fn repair(
        &self,
        req: DeletedCalendarEventRepairRequest,
        progress: Arc<JobProgress>,
        cancel: CancellationToken,
    ) -> Result<BackfillReceipt, BackfillError> {
        let page_size = req.page_size.unwrap_or_default();
        let events_per_second = req.events_per_second.unwrap_or(DEFAULT_EVENTS_PER_SECOND);
        let mut after_event_id = req.after_event_id;
        let mut read = 0;

        while !cancel.is_cancelled() {
            let permit = tokio::select! {
                biased;
                () = cancel.cancelled() => break,
                permit = self.gate.admit() => permit,
            };
            let started = Instant::now();
            let Some(page) = self
                .repair_page(
                    after_event_id.as_deref(),
                    page_size,
                    req.dry_run,
                    progress.job_id(),
                )
                .await?
            else {
                break;
            };
            drop(permit);

            progress
                .record_page(PageProgress {
                    cursor: &page.last_event_id,
                    processed: page.read,
                    updated: page.delete.deleted,
                    missing: page.gone,
                    failed: 0,
                })
                .await;
            read += page.read;
            after_event_id = Some(page.last_event_id);

            let resume_at = started + page_budget(page.read, events_per_second);
            tokio::select! {
                () = tokio::time::sleep_until(resume_at) => {}
                () = cancel.cancelled() => {}
            }
        }

        Ok(BackfillReceipt {
            enqueued: read,
            ..BackfillReceipt::default()
        })
    }

    #[tracing::instrument(
        name = "search.deleted_calendar_events.page",
        skip_all,
        fields(
            job_id = job_id.map(tracing::field::display),
            after_event_id,
            page_size = page_size.get(),
            dry_run,
            read = Empty,
            gone = Empty,
            gone_sample = Empty,
            deleted = Empty,
            not_found = Empty,
            last_event_id = Empty,
            outcome = Empty,
        ),
        err(Debug)
    )]
    async fn repair_page(
        &self,
        after_event_id: Option<&str>,
        page_size: PageSize,
        dry_run: bool,
        job_id: Option<&JobId>,
    ) -> Result<Option<FinishedPage>, BackfillError> {
        let span = tracing::Span::current();
        let source_failed = |e: Report| {
            span.record("outcome", "source_failed");
            BackfillError::Source(anyhow::anyhow!("{e:#}"))
        };

        let page = self
            .index
            .page_after(after_event_id, page_size)
            .await
            .map_err(|e| match e {
                CalendarEventIndexError::Refused(reason) => {
                    span.record("outcome", "refused");
                    BackfillError::Stopped {
                        reason,
                        cursor: after_event_id.map(str::to_owned),
                    }
                }
                e => {
                    span.record("outcome", "index_read_failed");
                    BackfillError::Index(anyhow::anyhow!("{e}"))
                }
            })?;
        let Some(last_event_id) = page.last().cloned() else {
            span.record("outcome", "exhausted");
            return Ok(None);
        };
        span.record("read", page.len());
        span.record("last_event_id", last_event_id.as_str());

        let parsed_page: Vec<(&str, Option<Uuid>)> = page
            .iter()
            .map(|raw| (raw.as_str(), Uuid::parse_str(raw).ok()))
            .collect();
        let page_uuids: Vec<Uuid> = parsed_page.iter().filter_map(|&(_, id)| id).collect();
        let on_replica = self
            .replica
            .existing_events(&page_uuids)
            .await
            .map_err(source_failed)?;
        let candidates: Vec<(&str, Option<Uuid>)> = parsed_page
            .into_iter()
            .filter(|&(_, id)| id.is_none_or(|uuid| !on_replica.contains(&uuid)))
            .collect();

        let gone: Vec<String> = if candidates.is_empty() {
            Vec::new()
        } else {
            let candidate_uuids: Vec<Uuid> = candidates.iter().filter_map(|&(_, id)| id).collect();
            let on_primary = self
                .primary
                .existing_events(&candidate_uuids)
                .await
                .map_err(source_failed)?;
            candidates
                .into_iter()
                .filter(|&(_, id)| id.is_none_or(|uuid| !on_primary.contains(&uuid)))
                .map(|(raw, _)| raw.to_owned())
                .collect()
        };
        span.record("gone", gone.len());

        if !gone.is_empty() {
            let sample = gone_sample(&gone);
            span.record("gone_sample", sample.as_str());
            tracing::info!(
                job_id = job_id.map(tracing::field::display),
                dry_run,
                gone = gone.len(),
                gone_sample = sample.as_str(),
                "calendar event repair page found indexed events whose row is gone"
            );
        }

        let delete = if dry_run || gone.is_empty() {
            CalendarEventDelete::default()
        } else {
            match self.index.delete(&gone).await {
                Ok(delete) => delete,
                Err(CalendarEventIndexError::Refused(reason)) => {
                    span.record("outcome", "refused");
                    return Err(BackfillError::Stopped {
                        reason,
                        cursor: after_event_id.map(str::to_owned),
                    });
                }
                Err(CalendarEventIndexError::ItemsFailed(reason)) => {
                    span.record("outcome", "items_failed");
                    return Err(BackfillError::Stopped {
                        reason,
                        cursor: after_event_id.map(str::to_owned),
                    });
                }
                Err(CalendarEventIndexError::Internal(e)) => {
                    span.record("outcome", "index_failed");
                    return Err(BackfillError::Index(anyhow::anyhow!("{e:#}")));
                }
            }
        };
        span.record("deleted", delete.deleted);
        span.record("not_found", delete.not_found);
        span.record("outcome", "finished");

        Ok(Some(FinishedPage {
            last_event_id,
            read: page.len(),
            gone: gone.len(),
            delete,
        }))
    }
}

const GONE_SAMPLE: usize = 10;

fn gone_sample(gone: &[String]) -> String {
    gone.iter()
        .take(GONE_SAMPLE)
        .cloned()
        .collect::<Vec<_>>()
        .join(",")
}

fn page_budget(events: usize, events_per_second: NonZeroU32) -> Duration {
    let events = u32::try_from(events).unwrap_or(u32::MAX);
    Duration::from_secs(1).saturating_mul(events) / events_per_second.get()
}
