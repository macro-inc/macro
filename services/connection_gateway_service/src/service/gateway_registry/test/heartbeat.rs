//! Registration and heartbeat rounds: what each writes, reads and keeps.

use super::*;

#[tokio::test(start_paused = true)]
async fn a_gateway_registers_and_sends_judge_rows_once_it_has_watched_a_peer_fall_silent() {
    let registry = FakeRegistry::holding(vec![silent_for("dead", HOUR)]);
    let manager = ConnectionManager::new(UnusedRepo);
    let dead_row = row_of("dead");
    assert!(
        !orphaned(&manager, &dead_row),
        "nothing is judged before the first read"
    );

    let mut registration = registered(&registry, &manager).await;
    let own = registry.records.lock().unwrap()[&GatewayId::from("self")].clone();
    assert!(own.booted_at.is_some());
    assert_eq!(own.booted_at, own.heartbeat_at);
    assert!(
        !orphaned(&manager, &dead_row),
        "an hour-old heartbeat by the wall clock is first seen now"
    );

    rounds_for(
        &registry,
        &mut registration,
        &manager,
        GATEWAY_DEAD_AFTER - GATEWAY_HEARTBEAT_INTERVAL,
    )
    .await;
    assert!(!orphaned(&manager, &dead_row));

    rounds_for(
        &registry,
        &mut registration,
        &manager,
        GATEWAY_HEARTBEAT_INTERVAL,
    )
    .await;
    assert!(orphaned(&manager, &dead_row));
    assert!(!orphaned(&manager, &row_of("self")));
}

#[tokio::test(start_paused = true)]
async fn registering_needs_the_heartbeat_but_not_the_read() {
    let registry = FakeRegistry::default();
    let manager = ConnectionManager::new(UnusedRepo);

    registry.fail_heartbeats(Fault::Fail);
    assert!(
        register(&registry, GatewayId::from("self"), &manager)
            .await
            .is_err(),
        "a gateway is registered before it writes a row naming it"
    );

    registry.fail_heartbeats(Fault::None);
    registry.fail_reads(Fault::Fail);
    registered(&registry, &manager).await;
    assert!(registry.holds("self"));
    assert!(!manager.liveness_is_fresh());
}

#[tokio::test(start_paused = true)]
async fn every_heartbeat_is_later_than_the_last() {
    let registry = FakeRegistry::default();
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;
    // A wall clock set back an hour.
    registration.heartbeat_at = unix_millis() + millis(HOUR);

    rounds_for(
        &registry,
        &mut registration,
        &manager,
        3 * GATEWAY_HEARTBEAT_INTERVAL,
    )
    .await;

    let heartbeats = registry.heartbeats.lock().unwrap().clone();
    assert_eq!(heartbeats.len(), 4);
    assert!(heartbeats[1..].windows(2).all(|pair| pair[0] < pair[1]));
    assert!(heartbeats[1] > registration.booted_at + millis(HOUR));
}

#[tokio::test(start_paused = true)]
async fn rows_naming_a_gateway_the_registry_lost_are_orphaned_after_the_threshold() {
    let registry = FakeRegistry::default();
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;
    let lost = row_of("lost");

    assert!(!orphaned(&manager, &lost), "noted for the next read");
    rounds_for(
        &registry,
        &mut registration,
        &manager,
        GATEWAY_HEARTBEAT_INTERVAL,
    )
    .await;

    // Registered after the read before, with rows of its own since.
    registry.insert(silent_for("new", Duration::ZERO));
    let new = row_of("new");
    assert!(!orphaned(&manager, &new));
    rounds_for(
        &registry,
        &mut registration,
        &manager,
        GATEWAY_DEAD_AFTER - GATEWAY_HEARTBEAT_INTERVAL,
    )
    .await;
    assert!(!orphaned(&manager, &lost));

    rounds_for(
        &registry,
        &mut registration,
        &manager,
        GATEWAY_HEARTBEAT_INTERVAL,
    )
    .await;
    assert!(orphaned(&manager, &lost));
    assert!(
        !orphaned(&manager, &new),
        "watched for a round less than the threshold"
    );
}

#[tokio::test(start_paused = true)]
async fn a_gateway_heard_of_before_a_failed_read_is_watched_from_the_next_good_one() {
    let registry = FakeRegistry::default();
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;
    let lost = row_of("lost");
    assert!(!orphaned(&manager, &lost));

    registry.fail_reads(Fault::Fail);
    rounds_for(
        &registry,
        &mut registration,
        &manager,
        GATEWAY_HEARTBEAT_INTERVAL,
    )
    .await;
    registry.fail_reads(Fault::None);
    // Found missing by the read a round later, and dead a threshold after.
    rounds_for(&registry, &mut registration, &manager, GATEWAY_DEAD_AFTER).await;
    assert!(!orphaned(&manager, &lost));

    rounds_for(
        &registry,
        &mut registration,
        &manager,
        GATEWAY_HEARTBEAT_INTERVAL,
    )
    .await;
    assert!(orphaned(&manager, &lost));
}

#[tokio::test(start_paused = true)]
async fn a_failed_read_breaks_the_count_however_soon_the_next_good_one_starts() {
    let registry = FakeRegistry::default();
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;
    let lost = row_of("lost");
    assert!(!orphaned(&manager, &lost), "noted for the next read");
    // Found missing by the next read, and watched for most of the threshold.
    rounds_for(
        &registry,
        &mut registration,
        &manager,
        GATEWAY_DEAD_AFTER - GATEWAY_HEARTBEAT_INTERVAL,
    )
    .await;

    // A slow round's read ends late, the next round's read fails, and the
    // round after starts its read within the gap limit of the slow one's
    // end. The entry may have been written back and deleted meanwhile.
    let slow = BACKGROUND_CALL_TIMEOUT - SECOND;
    tokio::time::advance(GATEWAY_HEARTBEAT_INTERVAL).await;
    let slow_round = Instant::now();
    registry.fail_heartbeats(Fault::Slow(slow));
    registry.fail_reads(Fault::Slow(slow));
    assert!(
        heartbeat_round(&registry, &mut registration, &manager)
            .await
            .is_continue()
    );
    let slow_read_ended = Instant::now();
    registry.fail_heartbeats(Fault::None);
    registry.fail_reads(Fault::Fail);
    tokio::time::advance(slow_round + GATEWAY_HEARTBEAT_INTERVAL - slow_read_ended).await;
    assert!(
        heartbeat_round(&registry, &mut registration, &manager)
            .await
            .is_continue()
    );
    registry.fail_reads(Fault::None);
    tokio::time::advance(GATEWAY_HEARTBEAT_INTERVAL).await;
    assert!(Instant::now().duration_since(slow_read_ended) <= GATEWAY_READ_GAP_LIMIT);
    assert!(
        heartbeat_round(&registry, &mut registration, &manager)
            .await
            .is_continue()
    );
    assert!(
        !orphaned(&manager, &lost),
        "watched past the threshold, but not across a failed read"
    );

    // Counted from the read after the failed one.
    rounds_for(
        &registry,
        &mut registration,
        &manager,
        GATEWAY_DEAD_AFTER - GATEWAY_HEARTBEAT_INTERVAL,
    )
    .await;
    assert!(!orphaned(&manager, &lost));
    rounds_for(
        &registry,
        &mut registration,
        &manager,
        GATEWAY_HEARTBEAT_INTERVAL,
    )
    .await;
    assert!(orphaned(&manager, &lost));
}

#[tokio::test(start_paused = true)]
async fn a_round_forgets_a_bounded_number_of_gateways_long_dead_and_keeps_the_rest() {
    let mut records: Vec<GatewayRecord> = (0..GATEWAY_FORGET_LIMIT_PER_ROUND + 2)
        .map(|n| silent_for(&format!("long-dead-{n}"), GATEWAY_FORGET_AFTER + MINUTE))
        .collect();
    records.push(silent_for("dead", HOUR));
    records.push(GatewayRecord {
        heartbeat_at: None,
        ..silent_for("unreadable", GATEWAY_FORGET_AFTER + MINUTE)
    });
    let registry = FakeRegistry::holding(records);
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;

    rounds_for(
        &registry,
        &mut registration,
        &manager,
        GATEWAY_DEAD_AFTER - GATEWAY_HEARTBEAT_INTERVAL,
    )
    .await;
    assert!(
        registry.forgotten.lock().unwrap().is_empty(),
        "not until this gateway has watched them fall silent"
    );

    rounds_for(
        &registry,
        &mut registration,
        &manager,
        GATEWAY_HEARTBEAT_INTERVAL,
    )
    .await;
    assert_eq!(
        registry.forgotten.lock().unwrap().len(),
        GATEWAY_FORGET_LIMIT_PER_ROUND
    );

    rounds_for(
        &registry,
        &mut registration,
        &manager,
        GATEWAY_HEARTBEAT_INTERVAL,
    )
    .await;
    assert_eq!(
        registry.forgotten.lock().unwrap().len(),
        GATEWAY_FORGET_LIMIT_PER_ROUND + 2
    );
    assert!(registry.holds("dead"));
    assert!(
        registry.holds("unreadable"),
        "nothing is concluded from a missing time"
    );
    assert!(
        orphaned(&manager, &row_of("long-dead-0")),
        "forgotten, its rows stay orphaned"
    );
}

#[tokio::test(start_paused = true)]
async fn a_failed_round_keeps_the_last_snapshot_and_the_sockets() {
    let registry = FakeRegistry::default();
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;
    let held = hold_connection(&manager, "held");

    registry.fail_heartbeats(Fault::Fail);
    registry.fail_reads(Fault::Fail);
    tokio::time::advance(GATEWAY_HEARTBEAT_INTERVAL).await;
    assert!(
        heartbeat_round(&registry, &mut registration, &manager)
            .await
            .is_continue()
    );

    assert!(manager.liveness_is_fresh());
    assert!(
        manager.has_connection("held"),
        "a short lapse cannot have been taken for a death"
    );
    assert!(manager.is_accepting());
    held.abort();
}
