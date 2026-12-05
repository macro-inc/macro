use super::*;
use crate::{
    constants::{
        BACKGROUND_CALL_TIMEOUT, GATEWAY_DEAD_AFTER, ORPHAN_PRUNE_DEDUPE_WINDOW,
        ORPHAN_PRUNE_LIMIT_PER_SEND,
    },
    service::{
        connection::{ConnectionManager, fake::CleanupRepo},
        gateway_registry::{GatewayRecord, millis},
    },
};
use connection_gateway_models::fanout::GatewayId;
use model_entity::EntityType;
use std::time::Duration;

const MINUTE: Duration = Duration::from_secs(60);

/// A registry snapshot read just now, holding `dead`, silent past the dead
/// threshold, and `alive`.
fn snapshot() -> RegistrySnapshot {
    let now = unix_millis();
    RegistrySnapshot::new(
        now,
        vec![
            GatewayRecord {
                gateway_id: GatewayId::from("dead"),
                booted_at: Some(now - millis(60 * MINUTE)),
                heartbeat_at: Some(now - millis(GATEWAY_DEAD_AFTER + MINUTE)),
            },
            GatewayRecord {
                gateway_id: GatewayId::from("alive"),
                booted_at: Some(now - millis(60 * MINUTE)),
                heartbeat_at: Some(now),
            },
        ],
    )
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

fn pruner(repo: &Arc<CleanupRepo>, snapshot: RegistrySnapshot) -> OrphanPruner {
    let (_, receiver) = watch::channel(snapshot);
    OrphanPruner::new(repo.clone(), receiver)
}

fn removed(repo: &CleanupRepo) -> Vec<String> {
    let mut removed = repo.orphans_removed.borrow().clone();
    removed.sort();
    removed
}

#[tokio::test(start_paused = true)]
async fn the_pruner_deletes_only_the_rows_the_current_snapshot_still_judges_orphaned() {
    let repo = Arc::new(CleanupRepo::default());
    // A send judged both orphaned against an older snapshot; since then
    // "alive" recorded a heartbeat again.
    let mut pruner = pruner(&repo, snapshot());

    let round = pruner
        .prune(vec![row("left-behind", "dead"), row("held", "alive")])
        .await;

    assert_eq!(
        round,
        PruneRound {
            duplicate: 0,
            kept: 1,
            deleted: 1,
            failed: 0,
        }
    );
    assert_eq!(removed(&repo), vec!["left-behind"]);
}

#[tokio::test(start_paused = true)]
async fn a_stale_snapshot_deletes_nothing() {
    let repo = Arc::new(CleanupRepo::default());
    let mut pruner = pruner(&repo, RegistrySnapshot::default());

    let round = pruner.prune(vec![row("left-behind", "dead")]).await;

    assert_eq!(round.kept, 1);
    assert!(removed(&repo).is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_row_handled_moments_ago_is_not_deleted_again_until_the_window_passes() {
    let repo = Arc::new(CleanupRepo::default());
    let mut pruner = pruner(&repo, snapshot());

    // Concurrent sends to one entity read and queue the same orphans.
    let first = pruner
        .prune(vec![row("left-behind", "dead"), row("left-behind", "dead")])
        .await;
    let again = pruner.prune(vec![row("left-behind", "dead")]).await;
    assert_eq!((first.deleted, first.duplicate), (1, 1));
    assert_eq!((again.deleted, again.duplicate), (0, 1));

    // A row whose delete failed is queued again by a later send.
    tokio::time::advance(ORPHAN_PRUNE_DEDUPE_WINDOW).await;
    let later = pruner.prune(vec![row("left-behind", "dead")]).await;
    assert_eq!(later.deleted, 1);
    assert_eq!(
        *repo.orphans_removed.borrow(),
        vec!["left-behind", "left-behind"]
    );
}

#[tokio::test(start_paused = true)]
async fn one_failed_delete_does_not_stop_the_others() {
    let repo = Arc::new(CleanupRepo {
        failing: vec!["second"],
        ..CleanupRepo::default()
    });
    let mut pruner = pruner(&repo, snapshot());

    let round = pruner
        .prune(vec![
            row("first", "dead"),
            row("second", "dead"),
            row("third", "dead"),
        ])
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
    let mut pruner = pruner(&repo, snapshot());
    let started = Instant::now();

    let round = pruner.prune(vec![row("left-behind", "dead")]).await;

    assert_eq!(started.elapsed(), BACKGROUND_CALL_TIMEOUT);
    assert_eq!(round.failed, 1);
}

#[tokio::test(start_paused = true)]
async fn sends_queue_orphans_for_the_running_pruner_without_waiting_on_it() {
    let repo = Arc::new(CleanupRepo::default());
    let manager = ConnectionManager::with_repo(repo.clone());
    manager.publish_registry_snapshot(snapshot());
    let tracker = TaskTracker::new();
    let shutdown = CancellationToken::new();
    manager.start_orphan_pruner(&tracker, shutdown.clone());

    let rows: Vec<StoredConnectionEntity> = (0..ORPHAN_PRUNE_LIMIT_PER_SEND + 10)
        .map(|n| row(&format!("left-behind-{n}"), "dead"))
        .collect();
    let queued = manager.queue_orphaned_entries(&rows.iter().collect::<Vec<_>>());

    assert_eq!(
        queued, ORPHAN_PRUNE_LIMIT_PER_SEND,
        "one send queues a bounded number"
    );
    repo.orphans_removed
        .subscribe()
        .wait_for(|removed| removed.len() == ORPHAN_PRUNE_LIMIT_PER_SEND)
        .await
        .unwrap();

    shutdown.cancel();
    tracker.close();
    tracker.wait().await;
}
