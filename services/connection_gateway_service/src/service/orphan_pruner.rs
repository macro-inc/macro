//! Deletes connection rows a dead gateway instance left behind, off the send
//! path. A send skips such rows and queues them here without waiting, so
//! however many it finds, and however many sends find the same ones, it
//! costs the send nothing and the table one conditional delete per row.

use crate::{
    constants::{
        CONNECTION_CLEANUP_CONCURRENCY, ORPHAN_PRUNE_BATCH, ORPHAN_PRUNE_DEDUPE_CAPACITY,
        ORPHAN_PRUNE_DEDUPE_WINDOW, ORPHAN_PRUNE_QUEUE_CAPACITY, ORPHAN_PRUNE_SCAN_LIMIT_PER_SEND,
    },
    model::{connection::StoredConnectionEntity, message::uuid_field},
    service::{
        connection::{ConnectionRepo, OrphanRemoval},
        gateway_registry::{RegistrySnapshot, bounded},
    },
};
use futures::{StreamExt, stream};
use opentelemetry::trace::{SpanContext, TraceContextExt as _};
use std::{
    collections::{HashMap, HashSet, hash_map::RandomState},
    hash::BuildHasher,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
};
use tokio::{
    sync::{mpsc, watch},
    time::Instant,
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::Instrument;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

#[cfg(test)]
mod test;

/// The most sends one pruner round links to.
const SENDER_LINKS_PER_ROUND: usize = 16;

/// An orphaned row a send handed to the pruner.
pub(crate) struct QueuedOrphan {
    entry: StoredConnectionEntity,
    /// The span that queued it within a send, which the round that handles
    /// it links to.
    queued_by: SpanContext,
}

impl QueuedOrphan {
    pub(crate) fn new(entry: StoredConnectionEntity, queued_by: SpanContext) -> Self {
        Self { entry, queued_by }
    }
}

/// The current span's context, to link a round to the send that queued its
/// rows.
pub(crate) fn current_span_context() -> SpanContext {
    tracing::Span::current()
        .context()
        .span()
        .span_context()
        .clone()
}

/// Which orphaned rows are queued for the pruner or were tried moments ago,
/// shared by the sends that queue rows and the pruner. Concurrent sends to
/// one entity read the same rows, and this keeps them from queuing each more
/// than once.
#[derive(Debug, Default)]
pub(crate) struct OrphanLedger {
    marks: Mutex<HashMap<u64, Mark>>,
    /// Keys rows by a hash of their key, so a send checks its rows without
    /// copying their keys. Two rows that collide only delay one of them.
    hasher: RandomState,
    /// Counts sends, to draw where each starts looking in its rows. Sends
    /// read an entity's rows in the same order, so from a fixed start, or
    /// one that every send moves on, the rows already queued or tried could
    /// be all an entity's sends ever look at while the rest wait.
    sends: AtomicUsize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Queued,
    /// The pruner tried to delete it then, whatever came of it.
    Attempted(Instant),
}

impl OrphanLedger {
    /// Offers up to [ORPHAN_PRUNE_SCAN_LIMIT_PER_SEND] of `entries` to
    /// `send` in order, from a point drawn afresh for each send and wrapping
    /// around, up to `limit` it takes, skipping rows queued already or tried
    /// within [ORPHAN_PRUNE_DEDUPE_WINDOW]. Stops at the first `send`
    /// refuses. Returns how many it took.
    pub(crate) fn queue(
        &self,
        entries: &[&StoredConnectionEntity],
        limit: usize,
        mut send: impl FnMut(&StoredConnectionEntity) -> bool,
    ) -> usize {
        if entries.is_empty() {
            return 0;
        }
        let scanned = entries.len().min(ORPHAN_PRUNE_SCAN_LIMIT_PER_SEND);
        let draw = self
            .hasher
            .hash_one(self.sends.fetch_add(1, Ordering::Relaxed));
        let start =
            usize::try_from(draw % u64::try_from(entries.len()).unwrap_or(u64::MAX)).unwrap_or(0);
        let (before, after) = entries.split_at(start);
        let now = Instant::now();
        let mut marks = self.lock();
        let mut queued = 0;
        for entry in after.iter().chain(before).take(scanned) {
            if queued >= limit {
                break;
            }
            let key = self.key(entry);
            match marks.get(&key) {
                Some(Mark::Queued) => continue,
                Some(Mark::Attempted(at))
                    if now.saturating_duration_since(*at) < ORPHAN_PRUNE_DEDUPE_WINDOW =>
                {
                    continue;
                }
                _ => {}
            }
            if marks.len() >= ORPHAN_PRUNE_DEDUPE_CAPACITY && !marks.contains_key(&key) {
                // Attempts are remembered only to spare repeat deletes.
                marks.retain(|_, mark| *mark == Mark::Queued);
                if marks.len() >= ORPHAN_PRUNE_DEDUPE_CAPACITY {
                    break;
                }
            }
            if !send(entry) {
                break;
            }
            marks.insert(key, Mark::Queued);
            queued += 1;
        }
        queued
    }

    /// Notes that the pruner tried to delete `entry` at `at`.
    fn attempted(&self, entry: &StoredConnectionEntity, at: Instant) {
        let key = self.key(entry);
        self.lock().insert(key, Mark::Attempted(at));
    }

    /// Forgets `entry`, which the pruner kept, so a later send can queue it.
    fn release(&self, entry: &StoredConnectionEntity) {
        let key = self.key(entry);
        self.lock().remove(&key);
    }

    /// Forgets attempts older than [ORPHAN_PRUNE_DEDUPE_WINDOW].
    fn expire(&self, now: Instant) {
        self.lock().retain(|_, mark| match mark {
            Mark::Queued => true,
            Mark::Attempted(at) => now.saturating_duration_since(*at) < ORPHAN_PRUNE_DEDUPE_WINDOW,
        });
    }

    fn key(&self, entry: &StoredConnectionEntity) -> u64 {
        self.hasher.hash_one((&entry.pk, &entry.sk))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Mark>> {
        self.marks.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Deletes queued orphaned rows that are still orphaned when it gets to them.
pub(crate) struct OrphanPruner {
    persistence: Arc<dyn ConnectionRepo>,
    snapshot: watch::Receiver<RegistrySnapshot>,
    ledger: Arc<OrphanLedger>,
}

/// What one round of the pruner did with its batch.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct PruneRound {
    /// Rows the registry snapshot no longer judged orphaned when their turn
    /// came.
    pub kept: usize,
    pub deleted: usize,
    /// Rows gone, replaced or pinged since they were read, left alone.
    pub superseded: usize,
    pub failed: usize,
    /// Rows left when the instance began shutting down.
    pub cancelled: usize,
}

enum Outcome {
    Kept,
    Removed(OrphanRemoval),
    Failed(anyhow::Error),
}

impl Outcome {
    fn name(&self) -> &'static str {
        match self {
            Outcome::Kept => "kept",
            Outcome::Removed(OrphanRemoval::Deleted) => "deleted",
            Outcome::Removed(OrphanRemoval::Superseded) => "superseded",
            Outcome::Failed(_) => "failed",
        }
    }
}

impl OrphanPruner {
    pub(crate) fn new(
        persistence: Arc<dyn ConnectionRepo>,
        snapshot: watch::Receiver<RegistrySnapshot>,
        ledger: Arc<OrphanLedger>,
    ) -> Self {
        Self {
            persistence,
            snapshot,
            ledger,
        }
    }

    /// Deletes the rows of `batch` the registry snapshot still judges
    /// orphaned when each one's turn comes, until `shutdown`. Each delete is
    /// conditional on the row being the one that was read, so a row
    /// rewritten or pinged since is kept.
    #[tracing::instrument(
        name = "connection_gateway.prune_orphaned_entries",
        skip_all,
        fields(
            queued_count = batch.len(),
            kept_count = tracing::field::Empty,
            deleted_count = tracing::field::Empty,
            superseded_count = tracing::field::Empty,
            failed_count = tracing::field::Empty,
            cancelled_count = tracing::field::Empty,
        )
    )]
    pub(crate) async fn prune(
        &self,
        batch: Vec<QueuedOrphan>,
        shutdown: &CancellationToken,
    ) -> PruneRound {
        let span = tracing::Span::current();
        link_senders(&span, &batch);
        self.ledger.expire(Instant::now());

        let queued = batch.len();
        // Owned rows, receiver and repository: a closure over borrowed ones
        // makes the spawned loop's future fail its `Send` bound.
        let mut outcomes = std::pin::pin!(
            stream::iter(batch)
                .map(|queued| {
                    let persistence = Arc::clone(&self.persistence);
                    let snapshot = self.snapshot.clone();
                    let ledger = Arc::clone(&self.ledger);
                    async move { prune_one(&*persistence, &snapshot, &ledger, queued.entry).await }
                })
                .buffer_unordered(CONNECTION_CLEANUP_CONCURRENCY)
                .take_until(shutdown.cancelled())
        );

        let mut round = PruneRound::default();
        let mut first_error = None;
        while let Some(outcome) = outcomes.next().await {
            match outcome {
                Outcome::Kept => round.kept += 1,
                Outcome::Removed(OrphanRemoval::Deleted) => round.deleted += 1,
                Outcome::Removed(OrphanRemoval::Superseded) => round.superseded += 1,
                Outcome::Failed(error) => {
                    round.failed += 1;
                    first_error.get_or_insert(error);
                }
            }
        }
        round.cancelled = queued - round.kept - round.deleted - round.superseded - round.failed;

        span.record("kept_count", round.kept);
        span.record("deleted_count", round.deleted);
        span.record("superseded_count", round.superseded);
        span.record("failed_count", round.failed);
        span.record("cancelled_count", round.cancelled);
        if let Some(error) = first_error {
            tracing::warn!(
                error = ?error,
                failed = round.failed,
                queued,
                "failed to delete connection rows left by a dead gateway"
            );
        }
        round
    }
}

/// Links `span` to the sends that queued `batch`, up to
/// [SENDER_LINKS_PER_ROUND] of them.
fn link_senders(span: &tracing::Span, batch: &[QueuedOrphan]) {
    let mut linked = HashSet::new();
    for queued in batch {
        if linked.len() >= SENDER_LINKS_PER_ROUND {
            break;
        }
        let sender = &queued.queued_by;
        if sender.is_valid() && linked.insert(sender.span_id()) {
            span.add_link(sender.clone());
        }
    }
}

/// Deletes `entry` if the registry snapshot still judges it orphaned now:
/// judged when its turn comes, not when its batch began, so a heartbeat seen
/// since keeps it.
async fn prune_one(
    persistence: &dyn ConnectionRepo,
    snapshot: &watch::Receiver<RegistrySnapshot>,
    ledger: &OrphanLedger,
    entry: StoredConnectionEntity,
) -> Outcome {
    // Only ids of the shape gateways mint are recorded: the row's partition
    // key may name a user, and its other fields are free text.
    let span = tracing::info_span!(
        "connection_gateway.delete_orphaned_entry",
        gateway_id = entry
            .gateway_id
            .as_ref()
            .and_then(|gateway| uuid_field(&gateway.0)),
        connection.id = uuid_field(&entry.connection_id),
        outcome = tracing::field::Empty,
    );
    let orphaned = snapshot.borrow().liveness().is_orphaned(&entry);
    let outcome = if orphaned {
        let result = bounded(persistence.remove_orphaned_entry(&entry))
            .instrument(span.clone())
            .await;
        ledger.attempted(&entry, Instant::now());
        match result {
            Ok(removal) => Outcome::Removed(removal),
            Err(error) => Outcome::Failed(error),
        }
    } else {
        ledger.release(&entry);
        Outcome::Kept
    };
    span.record("outcome", outcome.name());
    outcome
}

/// Runs `pruner` on `tracker` until `shutdown`, and returns the queue that
/// feeds it.
pub(crate) fn spawn(
    pruner: OrphanPruner,
    tracker: &TaskTracker,
    shutdown: CancellationToken,
) -> mpsc::Sender<QueuedOrphan> {
    let (queue, rows) = mpsc::channel(ORPHAN_PRUNE_QUEUE_CAPACITY);
    tracker.spawn(prune_rounds(pruner, rows, shutdown));
    queue
}

async fn prune_rounds(
    pruner: OrphanPruner,
    mut rows: mpsc::Receiver<QueuedOrphan>,
    shutdown: CancellationToken,
) {
    let mut batch = Vec::with_capacity(ORPHAN_PRUNE_BATCH);
    loop {
        let received = tokio::select! {
            () = shutdown.cancelled() => break,
            received = rows.recv_many(&mut batch, ORPHAN_PRUNE_BATCH) => received,
        };
        if received == 0 {
            break;
        }
        pruner.prune(std::mem::take(&mut batch), &shutdown).await;
    }
}
