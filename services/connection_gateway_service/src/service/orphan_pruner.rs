//! Deletes connection rows a dead gateway instance left behind, off the send
//! path. A send skips such rows and queues them here without waiting, so
//! however many it finds, and however many sends find the same ones, it
//! costs the send nothing and the table one conditional delete per row.

use crate::{
    constants::{
        CONNECTION_CLEANUP_CONCURRENCY, ORPHAN_PRUNE_BATCH, ORPHAN_PRUNE_DEDUPE_CAPACITY,
        ORPHAN_PRUNE_DEDUPE_WINDOW, ORPHAN_PRUNE_QUEUE_CAPACITY,
    },
    model::connection::StoredConnectionEntity,
    service::{
        connection::ConnectionRepo,
        gateway_registry::{RegistrySnapshot, bounded, unix_millis},
    },
};
use anyhow::Result;
use futures::{StreamExt, stream};
use std::{
    collections::{HashMap, hash_map::Entry},
    sync::Arc,
};
use tokio::{
    sync::{mpsc, watch},
    time::Instant,
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

#[cfg(test)]
mod test;

/// Deletes queued orphaned rows that are still orphaned when it gets to them.
pub(crate) struct OrphanPruner {
    persistence: Arc<dyn ConnectionRepo>,
    snapshot: watch::Receiver<RegistrySnapshot>,
    /// Rows handled within [ORPHAN_PRUNE_DEDUPE_WINDOW], by key, with when.
    recent: HashMap<(String, String), Instant>,
}

/// What one round of the pruner did with its batch.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct PruneRound {
    /// Rows handled within the dedupe window, left alone.
    pub duplicate: usize,
    /// Rows the current registry snapshot no longer judges orphaned.
    pub kept: usize,
    pub deleted: usize,
    pub failed: usize,
}

impl OrphanPruner {
    pub(crate) fn new(
        persistence: Arc<dyn ConnectionRepo>,
        snapshot: watch::Receiver<RegistrySnapshot>,
    ) -> Self {
        Self {
            persistence,
            snapshot,
            recent: HashMap::new(),
        }
    }

    /// Deletes the rows of `batch` the current registry snapshot still
    /// judges orphaned, unless they were handled moments ago. Each delete is
    /// conditional on the row being the one that was read, so a row
    /// rewritten since is kept.
    #[tracing::instrument(
        name = "connection_gateway.prune_orphaned_entries",
        skip_all,
        fields(
            queued_count = batch.len(),
            duplicate_count = tracing::field::Empty,
            kept_count = tracing::field::Empty,
            deleted_count = tracing::field::Empty,
            failed_count = tracing::field::Empty,
        )
    )]
    pub(crate) async fn prune(&mut self, batch: Vec<StoredConnectionEntity>) -> PruneRound {
        let queued = batch.len();
        let unseen = self.unseen(batch);
        let duplicate = queued - unseen.len();

        let orphaned: Vec<StoredConnectionEntity> = {
            let snapshot = self.snapshot.borrow();
            let liveness = snapshot.liveness_at(unix_millis());
            unseen
                .into_iter()
                .filter(|entry| liveness.is_orphaned(entry))
                .collect()
        };
        let kept = queued - duplicate - orphaned.len();

        let attempted = orphaned.len();
        // Owned rows and repository: a closure over borrowed ones makes the
        // spawned loop's future fail its `Send` bound.
        let results: Vec<Result<()>> = stream::iter(orphaned)
            .map(|entry| {
                let persistence = Arc::clone(&self.persistence);
                async move { bounded(persistence.remove_orphaned_entry(&entry)).await }
            })
            .buffer_unordered(CONNECTION_CLEANUP_CONCURRENCY)
            .collect()
            .await;
        let mut errors = results.into_iter().filter_map(Result::err);
        let first_error = errors.next();
        let failed = first_error.as_ref().map_or(0, |_| 1 + errors.count());
        let round = PruneRound {
            duplicate,
            kept,
            deleted: attempted - failed,
            failed,
        };

        let span = tracing::Span::current();
        span.record("duplicate_count", round.duplicate);
        span.record("kept_count", round.kept);
        span.record("deleted_count", round.deleted);
        span.record("failed_count", round.failed);
        if let Some(error) = first_error {
            tracing::warn!(
                error = ?error,
                failed,
                attempted,
                "failed to delete connection rows left by a dead gateway"
            );
        }
        round
    }

    /// The rows of `batch` not handled within the dedupe window, marking
    /// them handled now.
    fn unseen(&mut self, batch: Vec<StoredConnectionEntity>) -> Vec<StoredConnectionEntity> {
        let now = Instant::now();
        self.recent
            .retain(|_, handled| now.duration_since(*handled) < ORPHAN_PRUNE_DEDUPE_WINDOW);
        if self.recent.len() >= ORPHAN_PRUNE_DEDUPE_CAPACITY {
            self.recent.clear();
        }
        batch
            .into_iter()
            .filter(
                |entry| match self.recent.entry((entry.pk.clone(), entry.sk.clone())) {
                    Entry::Occupied(_) => false,
                    Entry::Vacant(slot) => {
                        slot.insert(now);
                        true
                    }
                },
            )
            .collect()
    }
}

/// Runs `pruner` on `tracker` until `shutdown`, and returns the queue that
/// feeds it.
pub(crate) fn spawn(
    pruner: OrphanPruner,
    tracker: &TaskTracker,
    shutdown: CancellationToken,
) -> mpsc::Sender<StoredConnectionEntity> {
    let (queue, rows) = mpsc::channel(ORPHAN_PRUNE_QUEUE_CAPACITY);
    tracker.spawn(prune_rounds(pruner, rows, shutdown));
    queue
}

async fn prune_rounds(
    mut pruner: OrphanPruner,
    mut rows: mpsc::Receiver<StoredConnectionEntity>,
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
        pruner.prune(std::mem::take(&mut batch)).await;
    }
}
