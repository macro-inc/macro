//! Repair of live documents the search index holds no record of.
//!
//! A document reaches search when its upload is indexed. When that index never
//! lands, later events cannot add it: a PDF is indexed only from the version
//! it is served from, and a rename or property edit only changes a document
//! already indexed. This job walks the live documents in id order, asks the
//! documents index which of each page it holds, and queues a full index of
//! the rest on the search event queue, the lane the documents backfill uses.
//! A dry run, the default, counts them and queues nothing.

use super::backfill_gate::BackfillGate;
use std::{
    collections::{BTreeMap, HashSet},
    num::NonZeroU32,
    sync::Arc,
    time::Duration,
};

use rootcause::Report;
use serde::Deserialize;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tracing::field::Empty;

use super::{
    email_attachment_status::PageSize,
    jobs::{JobId, JobProgress, PageProgress},
    models::{BackfillError, BackfillReceipt},
};

#[cfg(test)]
mod test;

/// Live documents read per second when the request names no rate.
const DEFAULT_DOCUMENTS_PER_SECOND: NonZeroU32 = NonZeroU32::new(1000).expect("1000 is not zero");

/// Full indexes queued per second when the request names no rate. Each one
/// costs the queue's workers a download and a parse, under the same cap as
/// every other backfill and the replays of live events.
const DEFAULT_QUEUED_PER_SECOND: NonZeroU32 = NonZeroU32::new(20).expect("20 is not zero");

/// Body of `POST /internal/backfill/missing-documents`.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MissingDocumentRepairRequest {
    /// Count the live documents the index lacks without queueing them.
    pub dry_run: bool,
    /// Start after this document id: the `cursor` of a stopped or failed job.
    pub after_document_id: Option<String>,
    /// Live documents per page; 500 when omitted.
    pub page_size: Option<PageSize>,
    /// Most live documents read per second; 1000 when omitted.
    pub documents_per_second: Option<NonZeroU32>,
    /// Most full indexes queued per second; 20 when omitted.
    pub queued_per_second: Option<NonZeroU32>,
}

impl Default for MissingDocumentRepairRequest {
    fn default() -> Self {
        Self {
            dry_run: true,
            after_document_id: None,
            page_size: None,
            documents_per_second: None,
            queued_per_second: None,
        }
    }
}

/// A live document that search should be able to find.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveDocument {
    pub id: String,
    pub file_type: String,
}

/// What queueing full indexes did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct QueuedFullIndexes {
    /// Full indexes the queue took.
    pub queued: usize,
    /// Full indexes the queue refused.
    pub not_queued: usize,
    /// Documents left unqueued: trashed or gone since, created in the last
    /// few minutes (their first index may still be on its way), or without a
    /// file type or version a full index can read.
    pub skipped: usize,
}

/// Reads of the live documents.
pub trait LiveDocuments: Send + Sync + 'static {
    /// Up to `limit` live documents with content whose id sorts after
    /// `after_document_id` (or from the first), in id order. Empty once past
    /// the last one.
    fn page_after(
        &self,
        after_document_id: Option<&str>,
        limit: PageSize,
    ) -> impl Future<Output = Result<Vec<LiveDocument>, Report>> + Send;
}

/// The documents index.
pub trait DocumentIndex: Send + Sync + 'static {
    /// The ids among `document_ids` the index holds a parent for.
    fn indexed(
        &self,
        document_ids: &[String],
    ) -> impl Future<Output = Result<HashSet<String>, Report>> + Send;
}

/// Where a document's full index is queued.
pub trait FullIndexQueue: Send + Sync + 'static {
    /// Queue a full index of each of `document_ids` that is still live.
    fn queue(
        &self,
        document_ids: &[String],
    ) -> impl Future<Output = Result<QueuedFullIndexes, Report>> + Send;
}

/// A page the job finished.
struct FinishedPage {
    last_document_id: String,
    read: usize,
    missing: usize,
    queued: QueuedFullIndexes,
}

/// The repair job. `live` reads the backfill replica: a document it shows that
/// the primary no longer has is found trashed when its full index runs.
pub struct MissingDocumentRepair<L, I, Q> {
    live: L,
    index: I,
    queue: Q,
    gate: BackfillGate,
}

impl<L: LiveDocuments, I: DocumentIndex, Q: FullIndexQueue> MissingDocumentRepair<L, I, Q> {
    pub fn new(live: L, index: I, queue: Q, gate: BackfillGate) -> Self {
        Self {
            live,
            index,
            queue,
            gate,
        }
    }

    /// Walk every live document, page by page, until the walk ends or the job
    /// is cancelled. Cancellation is checked between pages and ends a page's
    /// pause early.
    pub async fn repair(
        &self,
        req: MissingDocumentRepairRequest,
        progress: Arc<JobProgress>,
        cancel: CancellationToken,
    ) -> Result<BackfillReceipt, BackfillError> {
        let page_size = req.page_size.unwrap_or_default();
        let documents_per_second = req
            .documents_per_second
            .unwrap_or(DEFAULT_DOCUMENTS_PER_SECOND);
        let queued_per_second = req.queued_per_second.unwrap_or(DEFAULT_QUEUED_PER_SECOND);
        let mut after_document_id = req.after_document_id;
        let mut read = 0;
        let mut not_queued = 0;

        while !cancel.is_cancelled() {
            let permit = tokio::select! {
                biased;
                () = cancel.cancelled() => break,
                permit = self.gate.admit() => permit,
            };
            let started = Instant::now();
            let Some(page) = self
                .repair_page(
                    after_document_id.as_deref(),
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
                    cursor: &page.last_document_id,
                    processed: page.read,
                    updated: page.queued.queued,
                    missing: page.missing,
                    failed: 0,
                })
                .await;
            if page.queued.not_queued > 0 {
                progress.add_not_queued(page.queued.not_queued).await;
                not_queued += page.queued.not_queued;
            }
            read += page.read;
            after_document_id = Some(page.last_document_id);

            let resume_at = started
                + page_budget(page.read, documents_per_second)
                    .max(page_budget(page.queued.queued, queued_per_second));
            tokio::select! {
                () = tokio::time::sleep_until(resume_at) => {}
                () = cancel.cancelled() => {}
            }
        }

        Ok(BackfillReceipt {
            enqueued: read,
            not_queued,
        })
    }

    /// Read one page, find its documents the index lacks, and queue their
    /// full index unless this is a dry run. `None` once the walk is past the
    /// last live document.
    #[tracing::instrument(
        name = "search.missing_documents.page",
        skip_all,
        fields(
            job_id = job_id.map(tracing::field::display),
            after_document_id,
            page_size = page_size.get(),
            dry_run,
            read = Empty,
            missing = Empty,
            missing_by_type = Empty,
            missing_sample = Empty,
            queued = Empty,
            not_queued = Empty,
            skipped = Empty,
            last_document_id = Empty,
            outcome = Empty,
        ),
        err(Debug)
    )]
    async fn repair_page(
        &self,
        after_document_id: Option<&str>,
        page_size: PageSize,
        dry_run: bool,
        job_id: Option<&JobId>,
    ) -> Result<Option<FinishedPage>, BackfillError> {
        let span = tracing::Span::current();

        let page = self
            .live
            .page_after(after_document_id, page_size)
            .await
            .map_err(|e| {
                span.record("outcome", "source_failed");
                BackfillError::Source(anyhow::anyhow!("{e:#}"))
            })?;
        let Some(last) = page.last() else {
            span.record("outcome", "exhausted");
            return Ok(None);
        };
        let last_document_id = last.id.clone();
        span.record("read", page.len());
        span.record("last_document_id", last_document_id.as_str());

        let ids: Vec<String> = page.iter().map(|document| document.id.clone()).collect();
        let indexed = self.index.indexed(&ids).await.map_err(|e| {
            span.record("outcome", "index_read_failed");
            BackfillError::Index(anyhow::anyhow!("{e:#}"))
        })?;
        let missing: Vec<&LiveDocument> = page
            .iter()
            .filter(|document| !indexed.contains(&document.id))
            .collect();
        span.record("missing", missing.len());

        let mut queued = QueuedFullIndexes::default();
        if !missing.is_empty() {
            let by_type = missing_by_type(&missing);
            let sample = missing_sample(&missing);
            span.record("missing_by_type", by_type.as_str());
            span.record("missing_sample", sample.as_str());
            // Traces keep few of these pages, so the finds are also logged, to
            // check a dry run against the index by hand.
            tracing::info!(
                job_id = job_id.map(tracing::field::display),
                dry_run,
                missing = missing.len(),
                missing_by_type = by_type.as_str(),
                missing_sample = sample.as_str(),
                "missing document repair page found live documents the index lacks"
            );

            if !dry_run {
                let missing_ids: Vec<String> =
                    missing.iter().map(|document| document.id.clone()).collect();
                queued = self.queue.queue(&missing_ids).await.map_err(|e| {
                    span.record("outcome", "queue_failed");
                    BackfillError::Publish(anyhow::anyhow!("{e:#}"))
                })?;
            }
        }
        span.record("queued", queued.queued);
        span.record("not_queued", queued.not_queued);
        span.record("skipped", queued.skipped);
        span.record("outcome", "finished");

        Ok(Some(FinishedPage {
            last_document_id,
            read: page.len(),
            missing: missing.len(),
            queued,
        }))
    }
}

/// How many of a page's missing documents its span and log name.
const MISSING_SAMPLE: usize = 10;

/// Up to [`MISSING_SAMPLE`] missing document ids, comma separated.
fn missing_sample(missing: &[&LiveDocument]) -> String {
    missing
        .iter()
        .take(MISSING_SAMPLE)
        .map(|document| document.id.as_str())
        .collect::<Vec<_>>()
        .join(",")
}

/// The missing documents counted by file type, as `pdf:3,docx:1`.
fn missing_by_type(missing: &[&LiveDocument]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for document in missing {
        *counts.entry(document.file_type.as_str()).or_default() += 1;
    }
    counts
        .into_iter()
        .map(|(file_type, count)| format!("{file_type}:{count}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// How long a page that handled `items` must take to keep to `per_second`.
fn page_budget(items: usize, per_second: NonZeroU32) -> Duration {
    let items = u32::try_from(items).unwrap_or(u32::MAX);
    Duration::from_secs(1).saturating_mul(items) / per_second.get()
}
