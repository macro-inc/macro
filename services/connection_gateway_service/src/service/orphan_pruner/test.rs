use super::*;
use crate::{
    constants::{
        BACKGROUND_CALL_TIMEOUT, ORPHAN_PRUNE_LIMIT_PER_SEND, ORPHAN_PRUNE_SCAN_LIMIT_PER_SEND,
    },
    service::{
        connection::{ConnectionManager, fake::CleanupRepo},
        gateway_registry::{GatewayRecord, millis, unix_millis},
    },
};
use connection_gateway_models::fanout::GatewayId;
use model_entity::EntityType;
use std::time::Duration;

const MINUTE: Duration = Duration::from_secs(60);

/// A registry snapshot read just now, holding "dead" and "alive" and judging
/// `dead` dead.
fn snapshot_judging(dead: &[&str]) -> RegistrySnapshot {
    let now = unix_millis();
    let record = |gateway: &str| GatewayRecord {
        gateway_id: GatewayId::from(gateway),
        booted_at: Some(now - millis(60 * MINUTE)),
        heartbeat_at: Some(now - millis(10 * MINUTE)),
    };
    RegistrySnapshot::new(
        Instant::now(),
        now,
        vec![record("dead"), record("alive")],
        dead.iter().copied().map(GatewayId::from).collect(),
    )
}

/// A snapshot that judges the gateway "dead" dead.
fn snapshot() -> RegistrySnapshot {
    snapshot_judging(&["dead"])
}

/// A row written half an hour ago by `gateway`.
fn row(connection_id: &str, gateway: &str) -> StoredConnectionEntity {
    StoredConnectionEntity {
        pk: "#document#document-id".to_owned(),
        sk: connection_id.to_owned(),
        entity_type: EntityType::Document,
        entity_id: "document-id".to_owned(),
        connection_id: connection_id.to_owned(),
        created_at: unix_millis() - millis(30 * MINUTE),
        user_id: "macro|viewer@example.com".to_owned(),
        last_ping: None,
        gateway_id: Some(GatewayId::from(gateway)),
    }
}

fn queued(entries: impl IntoIterator<Item = StoredConnectionEntity>) -> Vec<QueuedOrphan> {
    entries
        .into_iter()
        .map(|entry| QueuedOrphan::new(entry, SpanContext::empty_context()))
        .collect()
}

fn dead_rows(count: usize) -> Vec<StoredConnectionEntity> {
    (0..count)
        .map(|n| row(&format!("left-behind-{n}"), "dead"))
        .collect()
}

/// A pruner over `repo`, the sender of the snapshot it judges by, and the
/// ledger it shares with sends.
fn pruner(
    repo: &Arc<CleanupRepo>,
    snapshot: RegistrySnapshot,
) -> (
    OrphanPruner,
    watch::Sender<RegistrySnapshot>,
    Arc<OrphanLedger>,
) {
    let (sender, receiver) = watch::channel(snapshot);
    let ledger = Arc::new(OrphanLedger::default());
    let pruner = OrphanPruner::new(repo.clone(), receiver, Arc::clone(&ledger));
    (pruner, sender, ledger)
}

fn removed(repo: &CleanupRepo) -> Vec<String> {
    let mut removed = repo.orphans_removed.borrow().clone();
    removed.sort();
    removed
}

/// A delete gate, closed, and the repository whose deletes wait on it.
fn gated_repo() -> (watch::Sender<bool>, Arc<CleanupRepo>) {
    let (gate, opened) = watch::channel(false);
    let repo = Arc::new(CleanupRepo {
        gate: Some(opened),
        ..CleanupRepo::default()
    });
    (gate, repo)
}

async fn deletes_started(repo: &CleanupRepo, count: usize) {
    repo.entered
        .subscribe()
        .wait_for(|entered| *entered == count)
        .await
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn the_pruner_deletes_only_the_rows_the_current_snapshot_still_judges_orphaned() {
    let repo = Arc::new(CleanupRepo::default());
    // A send judged both orphaned against an older snapshot; since then
    // "alive" recorded a heartbeat again.
    let (pruner, _snapshot, _ledger) = pruner(&repo, snapshot());

    let round = pruner
        .prune(
            queued([row("left-behind", "dead"), row("held", "alive")]),
            &CancellationToken::new(),
        )
        .await;

    assert_eq!(
        round,
        PruneRound {
            kept: 1,
            deleted: 1,
            ..PruneRound::default()
        }
    );
    assert_eq!(removed(&repo), vec!["left-behind"]);
}

#[tokio::test(start_paused = true)]
async fn a_stale_snapshot_deletes_nothing() {
    let repo = Arc::new(CleanupRepo::default());
    let (pruner, _snapshot, _ledger) = pruner(&repo, snapshot());
    tokio::time::advance(crate::constants::GATEWAY_SNAPSHOT_MAX_AGE + MINUTE).await;

    let round = pruner
        .prune(
            queued([row("left-behind", "dead")]),
            &CancellationToken::new(),
        )
        .await;

    assert_eq!(round.kept, 1);
    assert_eq!(*repo.entered.borrow(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_row_changed_since_it_was_read_counts_as_superseded_not_deleted() {
    let repo = Arc::new(CleanupRepo {
        superseded: vec!["pinged-since"],
        ..CleanupRepo::default()
    });
    let (pruner, _snapshot, _ledger) = pruner(&repo, snapshot());

    let round = pruner
        .prune(
            queued([row("left-behind", "dead"), row("pinged-since", "dead")]),
            &CancellationToken::new(),
        )
        .await;

    assert_eq!((round.deleted, round.superseded), (1, 1));
    assert_eq!(removed(&repo), vec!["left-behind"]);
}

#[tokio::test(start_paused = true)]
async fn one_failed_delete_does_not_stop_the_others() {
    let repo = Arc::new(CleanupRepo {
        failing: vec!["second"],
        ..CleanupRepo::default()
    });
    let (pruner, _snapshot, _ledger) = pruner(&repo, snapshot());

    let round = pruner
        .prune(
            queued([
                row("first", "dead"),
                row("second", "dead"),
                row("third", "dead"),
            ]),
            &CancellationToken::new(),
        )
        .await;

    assert_eq!((round.deleted, round.failed), (2, 1));
    assert_eq!(removed(&repo), vec!["first", "third"]);
}

#[tokio::test(start_paused = true)]
async fn a_hung_delete_times_out_instead_of_stalling_the_pruner() {
    let repo = Arc::new(CleanupRepo {
        hanging: true,
        ..CleanupRepo::default()
    });
    let (pruner, _snapshot, _ledger) = pruner(&repo, snapshot());
    let started = Instant::now();

    let round = pruner
        .prune(
            queued([row("left-behind", "dead")]),
            &CancellationToken::new(),
        )
        .await;

    assert_eq!(started.elapsed(), BACKGROUND_CALL_TIMEOUT);
    assert_eq!(round.failed, 1);
}

#[tokio::test(start_paused = true)]
async fn each_row_is_judged_when_its_turn_comes_not_when_the_batch_began() {
    let (gate, repo) = gated_repo();
    let (pruner, snapshot, _ledger) = pruner(&repo, snapshot());
    let rows = dead_rows(CONNECTION_CLEANUP_CONCURRENCY + 4);

    let round =
        tokio::spawn(async move { pruner.prune(queued(rows), &CancellationToken::new()).await });
    deletes_started(&repo, CONNECTION_CLEANUP_CONCURRENCY).await;
    // The owner's heartbeat shows up while the first deletes are in flight.
    snapshot.send_replace(snapshot_judging(&[]));
    gate.send_replace(true);

    let round = round.await.unwrap();
    assert_eq!(
        round,
        PruneRound {
            deleted: CONNECTION_CLEANUP_CONCURRENCY,
            kept: 4,
            ..PruneRound::default()
        }
    );
}

#[tokio::test(start_paused = true)]
async fn shutting_down_abandons_the_rest_of_the_batch_at_once() {
    let (_gate, repo) = gated_repo();
    let (pruner, _snapshot, _ledger) = pruner(&repo, snapshot());
    let shutdown = CancellationToken::new();
    let rows = dead_rows(CONNECTION_CLEANUP_CONCURRENCY + 4);

    let round = tokio::spawn({
        let shutdown = shutdown.clone();
        async move { pruner.prune(queued(rows), &shutdown).await }
    });
    deletes_started(&repo, CONNECTION_CLEANUP_CONCURRENCY).await;
    let started = Instant::now();
    shutdown.cancel();

    let round = round.await.unwrap();
    assert_eq!(started.elapsed(), Duration::ZERO);
    assert_eq!(
        round,
        PruneRound {
            cancelled: CONNECTION_CLEANUP_CONCURRENCY + 4,
            ..PruneRound::default()
        }
    );
    assert!(removed(&repo).is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_row_is_queued_once_and_not_again_until_moments_after_its_delete() {
    let repo = Arc::new(CleanupRepo::default());
    let (pruner, _snapshot, ledger) = pruner(&repo, snapshot());
    let entry = row("left-behind", "dead");
    let queue = |ledger: &OrphanLedger| ledger.queue(&[&entry, &entry], 10, |_| true);

    // Concurrent sends to one entity read and queue the same orphans.
    assert_eq!(queue(&ledger), 1);
    assert_eq!(queue(&ledger), 0, "already queued");

    pruner
        .prune(queued([entry.clone()]), &CancellationToken::new())
        .await;
    assert_eq!(queue(&ledger), 0, "tried moments ago");

    tokio::time::advance(ORPHAN_PRUNE_DEDUPE_WINDOW).await;
    assert_eq!(
        queue(&ledger),
        1,
        "a failed delete is retried by a later send"
    );
}

#[tokio::test(start_paused = true)]
async fn a_row_the_pruner_kept_can_be_queued_again_at_once() {
    let repo = Arc::new(CleanupRepo::default());
    let (pruner, _snapshot, ledger) = pruner(&repo, RegistrySnapshot::default());
    let entry = row("left-behind", "dead");

    assert_eq!(ledger.queue(&[&entry], 10, |_| true), 1);
    let round = pruner
        .prune(queued([entry.clone()]), &CancellationToken::new())
        .await;
    assert_eq!(round.kept, 1);

    assert_eq!(
        ledger.queue(&[&entry], 10, |_| true),
        1,
        "the first good registry read lets a send queue it"
    );
}

#[test]
fn the_ledger_takes_rows_up_to_the_limit_and_stops_at_a_full_queue() {
    let ledger = OrphanLedger::default();
    let rows = dead_rows(5);
    let entries: Vec<&StoredConnectionEntity> = rows.iter().collect();

    assert_eq!(ledger.queue(&entries, 2, |_| true), 2);

    let mut room: usize = 1;
    let taken = ledger.queue(&entries, 10, |_| {
        let fits = room > 0;
        room = room.saturating_sub(1);
        fits
    });
    assert_eq!(taken, 1);
    assert_eq!(
        ledger.queue(&entries, 10, |_| true),
        2,
        "a row the queue refused is not marked"
    );
}

/// Sends enough that a row a send has even odds of looking at is all but
/// certainly looked at by one of them.
const SENDS: usize = 48;

#[test]
fn a_send_looks_at_a_bounded_number_of_its_orphans_and_later_sends_at_the_rest() {
    let ledger = OrphanLedger::default();
    let rows = dead_rows(ORPHAN_PRUNE_SCAN_LIMIT_PER_SEND + 1);
    let entries: Vec<&StoredConnectionEntity> = rows.iter().collect();
    let mut offered = Vec::new();
    let mut offer = |entry: &StoredConnectionEntity| {
        offered.push(entry.connection_id.clone());
        true
    };

    assert_eq!(
        ledger.queue(&entries, entries.len(), &mut offer),
        ORPHAN_PRUNE_SCAN_LIMIT_PER_SEND,
        "a send looks at no more of its rows than the scan limit"
    );
    // A later send misses the row left only when it starts just past it.
    let later: usize = (0..SENDS)
        .map(|_| ledger.queue(&entries, entries.len(), &mut offer))
        .sum();
    assert_eq!(later, 1);
    assert_eq!(ledger.queue(&[], 1, &mut offer), 0);
    assert_eq!(offered.len(), rows.len());
    offered.sort();
    offered.dedup();
    assert_eq!(offered.len(), rows.len(), "every row came up, and once");
}

#[test]
fn rows_past_the_scan_limit_get_their_turn_whatever_sends_come_between() {
    let ledger = OrphanLedger::default();
    let rows = dead_rows(2 * ORPHAN_PRUNE_SCAN_LIMIT_PER_SEND);
    let entries: Vec<&StoredConnectionEntity> = rows.iter().collect();
    let (first, rest) = entries.split_at(ORPHAN_PRUNE_SCAN_LIMIT_PER_SEND);
    let elsewhere: Vec<StoredConnectionEntity> = (0..ORPHAN_PRUNE_SCAN_LIMIT_PER_SEND)
        .map(|n| row(&format!("elsewhere-{n}"), "dead"))
        .collect();
    let elsewhere: Vec<&StoredConnectionEntity> = elsewhere.iter().collect();

    // The first rows are queued already, and a send with a scan limit of
    // rows comes between every two sends that see them all.
    assert_eq!(ledger.queue(first, first.len(), |_| true), first.len());
    let mut queued = HashSet::new();
    for _ in 0..SENDS {
        ledger.queue(&elsewhere, elsewhere.len(), |_| true);
        ledger.queue(&entries, entries.len(), |entry| {
            queued.insert(entry.connection_id.clone());
            true
        });
    }
    assert_eq!(queued.len(), rest.len(), "every row past the first came up");
}

#[tokio::test(start_paused = true)]
async fn a_full_ledger_forgets_attempts_before_it_refuses_rows() {
    let ledger = OrphanLedger::default();
    let rows = dead_rows(ORPHAN_PRUNE_DEDUPE_CAPACITY + 1);
    let entries: Vec<&StoredConnectionEntity> = rows.iter().collect();
    let (attempted, extra) = entries.split_at(ORPHAN_PRUNE_DEDUPE_CAPACITY);

    let queued: usize = attempted
        .chunks(ORPHAN_PRUNE_SCAN_LIMIT_PER_SEND)
        .map(|chunk| ledger.queue(chunk, chunk.len(), |_| true))
        .sum();
    assert_eq!(queued, ORPHAN_PRUNE_DEDUPE_CAPACITY);
    assert_eq!(ledger.queue(extra, 1, |_| true), 0, "full of queued rows");

    for entry in attempted {
        ledger.attempted(entry, Instant::now());
    }
    assert_eq!(ledger.queue(extra, 1, |_| true), 1);
}

#[tokio::test(start_paused = true)]
async fn sends_queue_orphans_for_the_running_pruner_without_waiting_on_it() {
    let repo = Arc::new(CleanupRepo::default());
    let manager = ConnectionManager::with_repo(repo.clone());
    manager.publish_registry_snapshot(snapshot());
    let tracker = TaskTracker::new();
    let shutdown = CancellationToken::new();
    manager.start_orphan_pruner(&tracker, shutdown.clone());

    let rows = dead_rows(ORPHAN_PRUNE_LIMIT_PER_SEND + 10);
    let entries: Vec<&StoredConnectionEntity> = rows.iter().collect();
    let queued = manager.queue_orphaned_entries(&entries);

    assert_eq!(
        queued, ORPHAN_PRUNE_LIMIT_PER_SEND,
        "one send queues a bounded number"
    );
    assert_eq!(
        manager.queue_orphaned_entries(&entries),
        rows.len() - ORPHAN_PRUNE_LIMIT_PER_SEND,
        "a second send to the entity queues only the rows the first left"
    );
    repo.orphans_removed
        .subscribe()
        .wait_for(|removed| removed.len() == rows.len())
        .await
        .unwrap();

    shutdown.cancel();
    tracker.close();
    tracker.wait().await;
}
