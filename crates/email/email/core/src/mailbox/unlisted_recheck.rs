//! Rechecking the Outlook mail Macro stores in folders the mailbox's folder
//! catalog does not list. Until discovery recorded the Recoverable Items
//! folders, a message deleted for good was read there and stored as mail in
//! an unknown folder, which shows in Archived and All mail; nothing reads it
//! again on its own. The recheck queues each such message as import work, so
//! the sync workers read it through the mailbox's request gate and settle it
//! as reconciliation settles any message: one deleted for good or gone is
//! marked absent, anything else stays. Run by the
//! `recheck_outlook_unlisted_mail` binary;
//! `docs/runbooks/outlook-unlisted-mail-recheck.md` is the procedure.

use super::{MailboxError, MailboxKey};
use futures::StreamExt as _;
use std::future::Future;
use std::time::{Duration, Instant};
use tracing::{Instrument as _, Span};
use uuid::Uuid;

#[cfg(test)]
mod test;

/// A stored message the recheck reads again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub message_id: Uuid,
    /// Its folder is one of the Recoverable Items folders discovery recorded,
    /// so the read is expected to find it deleted for good.
    pub recoverable: bool,
}

/// Where a link stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkRecheck {
    NotOutlook,
    /// Sync is off, the link needs reauthorization or its mailbox is
    /// unavailable, so no worker would read its messages.
    Inactive,
    /// Discovery has not recorded the Recoverable Items folders since the
    /// switch that reads them came on, or the catalog is incomplete, so a read
    /// could not tell mail deleted for good from mail in an unknown folder.
    Undiscovered,
    /// An import is running or import work is queued, such as a batch an
    /// earlier run left. A rerun takes the link once it has finished.
    Importing,
    /// The stored messages in folders the catalog does not list and not
    /// marked gone, those in recorded Recoverable Items folders first.
    Due {
        mailbox: MailboxKey,
        candidates: Vec<Candidate>,
    },
}

/// How a queued batch stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchProgress {
    /// Messages of the batch still wait for a worker.
    Running { pending: i64 },
    /// No message of the batch is queued any more.
    Done {
        /// Marked gone: deleted for good, or not found.
        settled: i64,
        /// Given up on by the workers after repeated failures.
        abandoned: i64,
    },
    /// The link was disconnected, paused, reconnected, needs reauthorization
    /// or its mailbox became unavailable, so the batch will not finish.
    Interrupted,
}

/// What happened to one link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum LinkOutcome {
    NotOutlook,
    Inactive,
    Undiscovered,
    Importing,
    /// No message is stored in a folder the catalog does not list.
    Clean,
    /// Dry run: messages would be rechecked and were left alone.
    Planned,
    /// Every batch finished.
    Rechecked,
    /// The link was reconnected or stopped syncing before a batch was queued.
    Changed,
    Interrupted,
}

/// Messages by what the recheck found, for one link or a whole run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecheckCounts {
    /// Candidates in a recorded Recoverable Items folder.
    pub recoverable: i64,
    /// Candidates in any other folder the catalog does not list.
    pub other: i64,
    pub batches: i64,
    /// Messages queued: candidates still unlisted and not marked gone when
    /// their batch was queued.
    pub queued: i64,
    /// Marked gone: deleted for good, or not found.
    pub settled: i64,
    /// Graph still holds them outside Recoverable Items, so they stay.
    pub found: i64,
    /// Given up on by the workers after repeated failures.
    pub abandoned: i64,
}

impl RecheckCounts {
    pub fn add(&mut self, other: &Self) {
        self.recoverable += other.recoverable;
        self.other += other.other;
        self.batches += other.batches;
        self.queued += other.queued;
        self.settled += other.settled;
        self.found += other.found;
        self.abandoned += other.abandoned;
    }
}

/// One link's outcome and counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkReport {
    pub outcome: LinkOutcome,
    pub counts: RecheckCounts,
}

/// Whether a run writes anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecheckMode {
    Apply,
    /// Report what each link would recheck; no writes.
    Verify,
}

pub trait UnlistedRecheckRepository: Send + Sync + 'static {
    /// Every Outlook link, oldest connection first.
    fn outlook_links(&self) -> impl Future<Output = Result<Vec<Uuid>, MailboxError>> + Send;
    fn link_recheck(
        &self,
        link_id: Uuid,
    ) -> impl Future<Output = Result<LinkRecheck, MailboxError>> + Send;
    /// Queues as import work, under the link's lock, those of `message_ids`
    /// still stored in a folder the catalog does not list and not marked gone.
    /// `None` when the link is no longer this active generation; otherwise the
    /// provider ids queued.
    fn queue_batch(
        &self,
        mailbox: MailboxKey,
        message_ids: &[Uuid],
    ) -> impl Future<Output = Result<Option<Vec<String>>, MailboxError>> + Send;
    fn batch_progress(
        &self,
        mailbox: MailboxKey,
        provider_ids: &[String],
    ) -> impl Future<Output = Result<BatchProgress, MailboxError>> + Send;
}

/// A waiting batch is logged every sixth check: every minute at the default
/// ten-second interval.
const CHECKS_PER_PROGRESS_LOG: u32 = 6;

pub struct UnlistedRecheckService<R> {
    repo: R,
    batch_size: usize,
    check_every: Duration,
}

impl<R: UnlistedRecheckRepository> UnlistedRecheckService<R> {
    pub fn new(repo: R, batch_size: usize) -> Self {
        Self {
            repo,
            batch_size: batch_size.max(1),
            check_every: Duration::from_secs(10),
        }
    }

    /// The links to visit: `requested` in the order given, else every Outlook
    /// link, oldest connection first.
    pub async fn links(&self, requested: Option<Vec<Uuid>>) -> Result<Vec<Uuid>, MailboxError> {
        match requested {
            Some(links) => Ok(links),
            None => self.repo.outlook_links().await,
        }
    }

    /// Visits `links` in order, at most `concurrency` at a time; a link holds
    /// its slot until its last batch has finished.
    pub async fn run(
        &self,
        links: Vec<Uuid>,
        concurrency: usize,
        mode: RecheckMode,
    ) -> Vec<(Uuid, Result<LinkReport, MailboxError>)> {
        futures::stream::iter(links)
            .map(|link_id| async move { (link_id, self.link(link_id, mode).await) })
            .buffer_unordered(concurrency.max(1))
            .collect()
            .await
    }

    async fn link(&self, link_id: Uuid, mode: RecheckMode) -> Result<LinkReport, MailboxError> {
        let span = tracing::info_span!(
            "outlook.unlisted_recheck.link",
            mailbox.link_id = %link_id,
            outlook.recheck_recoverable = tracing::field::Empty,
            outlook.recheck_other = tracing::field::Empty,
            outlook.recheck_batches = tracing::field::Empty,
            outlook.recheck_queued = tracing::field::Empty,
            outlook.recheck_settled = tracing::field::Empty,
            outlook.recheck_found = tracing::field::Empty,
            outlook.recheck_abandoned = tracing::field::Empty,
            outlook.recheck_outcome = tracing::field::Empty,
            otel.status_description = tracing::field::Empty,
        );
        let result = self.recheck(link_id, mode).instrument(span.clone()).await;
        match &result {
            Ok(report) => {
                let outcome: &'static str = report.outcome.into();
                let counts = report.counts;
                span.record("outlook.recheck_batches", counts.batches);
                span.record("outlook.recheck_queued", counts.queued);
                span.record("outlook.recheck_settled", counts.settled);
                span.record("outlook.recheck_found", counts.found);
                span.record("outlook.recheck_abandoned", counts.abandoned);
                span.record("outlook.recheck_outcome", outcome);
                tracing::info!(
                    parent: &span,
                    %link_id,
                    outcome,
                    recoverable = counts.recoverable,
                    other = counts.other,
                    queued = counts.queued,
                    settled = counts.settled,
                    found = counts.found,
                    abandoned = counts.abandoned,
                    "outlook unlisted recheck link done"
                );
            }
            Err(error) => {
                span.record("outlook.recheck_outcome", "failed");
                span.record("otel.status_description", tracing::field::display(error));
                tracing::warn!(parent: &span, %link_id, error = %error, "outlook unlisted recheck link failed");
            }
        }
        result
    }

    async fn recheck(&self, link_id: Uuid, mode: RecheckMode) -> Result<LinkReport, MailboxError> {
        let mut counts = RecheckCounts::default();
        let report = |outcome, counts| Ok(LinkReport { outcome, counts });
        let (mailbox, candidates) = match self.repo.link_recheck(link_id).await? {
            LinkRecheck::NotOutlook => return report(LinkOutcome::NotOutlook, counts),
            LinkRecheck::Inactive => return report(LinkOutcome::Inactive, counts),
            LinkRecheck::Undiscovered => return report(LinkOutcome::Undiscovered, counts),
            LinkRecheck::Importing => return report(LinkOutcome::Importing, counts),
            LinkRecheck::Due {
                mailbox,
                candidates,
            } => (mailbox, candidates),
        };
        counts.recoverable = span_count(candidates.iter().filter(|c| c.recoverable).count());
        counts.other = span_count(candidates.len()) - counts.recoverable;
        let span = Span::current();
        span.record("outlook.recheck_recoverable", counts.recoverable);
        span.record("outlook.recheck_other", counts.other);
        if candidates.is_empty() {
            return report(LinkOutcome::Clean, counts);
        }
        if mode == RecheckMode::Verify {
            return report(LinkOutcome::Planned, counts);
        }
        for (index, batch) in candidates.chunks(self.batch_size).enumerate() {
            let batch_span = tracing::info_span!(
                "outlook.unlisted_recheck.batch",
                mailbox.link_id = %link_id,
                outlook.recheck_batch = index + 1,
                outlook.recheck_batch_size = batch.len(),
                outlook.recheck_queued = tracing::field::Empty,
                outlook.recheck_settled = tracing::field::Empty,
                outlook.recheck_found = tracing::field::Empty,
                outlook.recheck_abandoned = tracing::field::Empty,
                outlook.recheck_batch_outcome = tracing::field::Empty,
            );
            let end = self
                .batch(mailbox, index + 1, batch)
                .instrument(batch_span.clone())
                .await?;
            batch_span.record("outlook.recheck_batch_outcome", end.name());
            match end {
                BatchEnd::Changed => return report(LinkOutcome::Changed, counts),
                BatchEnd::Interrupted => return report(LinkOutcome::Interrupted, counts),
                BatchEnd::Done(batch) => counts.add(&batch),
            }
        }
        report(LinkOutcome::Rechecked, counts)
    }

    /// Queues one batch and waits until none of it is queued.
    async fn batch(
        &self,
        mailbox: MailboxKey,
        number: usize,
        batch: &[Candidate],
    ) -> Result<BatchEnd, MailboxError> {
        let message_ids: Vec<Uuid> = batch.iter().map(|c| c.message_id).collect();
        let Some(queued) = self.repo.queue_batch(mailbox, &message_ids).await? else {
            return Ok(BatchEnd::Changed);
        };
        let span = Span::current();
        let mut counts = RecheckCounts {
            batches: 1,
            queued: span_count(queued.len()),
            ..RecheckCounts::default()
        };
        span.record("outlook.recheck_queued", counts.queued);
        if queued.is_empty() {
            return Ok(BatchEnd::Done(counts));
        }

        // The workers report nothing to this process, so the batch's queue
        // rows are read on an interval. A batch waits behind live mail and
        // other import work, for good while imports are paused, so the wait
        // reports itself every minute.
        let started = Instant::now();
        let mut checks = tokio::time::interval(self.check_every);
        let mut checked: u32 = 0;
        loop {
            checks.tick().await;
            checked = checked.saturating_add(1);
            match self.repo.batch_progress(mailbox, &queued).await? {
                BatchProgress::Running { pending } => {
                    if checked.is_multiple_of(CHECKS_PER_PROGRESS_LOG) {
                        tracing::info!(
                            link_id = %mailbox.link_id,
                            batch = number,
                            pending,
                            seconds = started.elapsed().as_secs(),
                            "outlook unlisted recheck batch still waiting"
                        );
                    }
                }
                BatchProgress::Done { settled, abandoned } => {
                    counts.settled = settled;
                    counts.abandoned = abandoned;
                    counts.found = (counts.queued - settled - abandoned).max(0);
                    span.record("outlook.recheck_settled", counts.settled);
                    span.record("outlook.recheck_found", counts.found);
                    span.record("outlook.recheck_abandoned", counts.abandoned);
                    tracing::info!(
                        link_id = %mailbox.link_id,
                        batch = number,
                        queued = counts.queued,
                        settled = counts.settled,
                        found = counts.found,
                        abandoned = counts.abandoned,
                        seconds = started.elapsed().as_secs(),
                        "outlook unlisted recheck batch done"
                    );
                    return Ok(BatchEnd::Done(counts));
                }
                BatchProgress::Interrupted => {
                    tracing::info!(
                        link_id = %mailbox.link_id,
                        batch = number,
                        seconds = started.elapsed().as_secs(),
                        "outlook unlisted recheck batch interrupted"
                    );
                    return Ok(BatchEnd::Interrupted);
                }
            }
        }
    }
}

/// How one batch ended.
enum BatchEnd {
    Changed,
    Done(RecheckCounts),
    Interrupted,
}

impl BatchEnd {
    fn name(&self) -> &'static str {
        match self {
            Self::Changed => "changed",
            Self::Done(_) => "done",
            Self::Interrupted => "interrupted",
        }
    }
}

fn span_count(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}
