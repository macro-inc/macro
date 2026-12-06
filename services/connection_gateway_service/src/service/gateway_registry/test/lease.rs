//! The lease: when it expires, and the exit that follows.

use super::*;

/// However a socket's admission interleaves with the exit's sweep, none
/// outlives it: the sweep lists it, or its own lease check refuses it, and a
/// refused socket writes no row.
///
/// Runs in real time: the sockets must contend on several threads, and only
/// a single-threaded runtime can pause its clock. A cancelled forwarder ends
/// at once, so the timeout only bounds how long a failure takes to show.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_socket_admitted_around_the_exit_sweep_outlives_it() {
    const ROUNDS: usize = 500;
    const HANDLERS: usize = 8;
    for _ in 0..ROUNDS {
        let repo = Arc::new(CleanupRepo::default());
        let manager = ConnectionManager::with_repo(repo.clone());
        let start = Arc::new(tokio::sync::Barrier::new(HANDLERS + 1));
        let (handlers, forwarders): (Vec<_>, Vec<_>) = (0..HANDLERS)
            .map(|handler| {
                let (manager, start) = (manager.clone(), Arc::clone(&start));
                let forwarder = tokio::spawn(std::future::pending::<()>());
                let abort_handle = forwarder.abort_handle();
                let handler = tokio::spawn(async move {
                    let (sender, _receiver) = mpsc::channel(1);
                    let id = format!("connection-{handler}");
                    start.wait().await;
                    manager
                        .add_connection(
                            EntityType::User
                                .with_entity_str("user-id")
                                .with_connection_str(&id)
                                .with_user_str("user-id"),
                            sender,
                            abort_handle,
                        )
                        .await
                        .err()
                        .map(|error| {
                            assert!(
                                matches!(error, AddConnectionError::LeaseExpired),
                                "{error:?}"
                            );
                            id
                        })
                });
                (handler, forwarder)
            })
            .unzip();
        start.wait().await;
        manager.lease().expire_for_deleted_entry();
        manager.drop_all_connections().await;

        let mut refused = Vec::new();
        for handler in handlers {
            refused.extend(handler.await.unwrap());
        }
        let inserted = inserted(&repo);
        assert!(
            refused.iter().all(|id| !inserted.contains(id)),
            "a refused socket writes no row"
        );
        for forwarder in forwarders {
            let abort = forwarder.abort_handle();
            let ended = tokio::time::timeout(10 * SECOND, forwarder).await;
            abort.abort();
            assert!(
                ended.is_ok_and(|ended| ended.is_err_and(|error| error.is_cancelled())),
                "every socket is let go, by the sweep or by its own refusal"
            );
        }
        assert!(manager.connections.is_empty());
        assert_eq!(manager.connection_count.load(Ordering::SeqCst), 0);
    }
}

/// A row that fails to write is a failure to report, not a refusal, even
/// when the lease expires while the write is in flight.
#[tokio::test(start_paused = true)]
async fn a_failed_write_is_not_taken_for_a_refusal_when_the_lease_expires_meanwhile() {
    let expiring: Arc<OnceLock<ConnectionManager>> = Arc::default();
    let during = Arc::clone(&expiring);
    let repo = CleanupRepo {
        failing_insert: Some(Box::new(move || {
            during
                .get()
                .expect("the manager is set before any insert")
                .lease()
                .expire_for_deleted_entry();
        })),
        ..CleanupRepo::default()
    };
    let manager = ConnectionManager::new(repo);
    expiring.set(manager.clone()).ok();
    manager.lease().renew(Renewal::now());
    let (sender, _receiver) = mpsc::channel(1);
    let forwarder = tokio::spawn(std::future::pending::<()>());

    let added = manager
        .add_connection(
            EntityType::User
                .with_entity_str("user-id")
                .with_connection_str("new-connection")
                .with_user_str("user-id"),
            sender,
            forwarder.abort_handle(),
        )
        .await;

    assert!(
        matches!(added, Err(AddConnectionError::Persistence(_))),
        "{added:?}"
    );
    assert!(
        !manager.is_accepting(),
        "the lease expired during the write"
    );
    forwarder.abort();
}

#[tokio::test(start_paused = true)]
async fn a_gateway_whose_heartbeat_lapses_drops_its_sockets_and_signals_its_exit() {
    let registry = FakeRegistry::default();
    let repo = Arc::new(CleanupRepo::default());
    let manager = ConnectionManager::with_repo(repo.clone());
    let mut registration = registered(&registry, &manager).await;
    let held = hold_connection(&manager, "held");
    let lapsed = manager.lapsed();

    registry.fail_heartbeats(Fault::Fail);
    tokio::time::advance(GATEWAY_EVICT_SELF_AFTER - SECOND).await;
    assert!(
        heartbeat_round(&registry, &mut registration, &manager)
            .await
            .is_continue()
    );
    assert!(manager.has_connection("held"));
    assert!(manager.is_accepting());

    tokio::time::advance(SECOND).await;
    assert!(
        !manager.is_accepting(),
        "refuses sockets from the moment the lease lapses"
    );
    assert!(refuses_a_socket(&manager, &repo).await);
    assert!(
        heartbeat_round(&registry, &mut registration, &manager)
            .await
            .is_break()
    );
    assert!(
        !manager.has_connection("held"),
        "dropped before others can take the gateway for dead"
    );
    assert!(held.await.unwrap_err().is_cancelled());
    lapsed.await;
    assert_eq!(
        manager.lease().expired().map(|expired| expired.expiry),
        Some(Expiry::HeartbeatLapsed)
    );

    registry.fail_heartbeats(Fault::None);
    assert!(
        !manager.is_accepting(),
        "never accepts again: a new instance replaces it"
    );
}

#[tokio::test(start_paused = true)]
async fn a_gateway_whose_entry_is_deleted_exits_at_its_next_heartbeat_without_writing_it_back() {
    let registry = FakeRegistry::default();
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;
    let held = hold_connection(&manager, "held");
    let lapsed = manager.lapsed();
    let written = registry.heartbeats.lock().unwrap().len();

    registry.delete("self");
    assert!(
        manager.is_accepting(),
        "nothing is known of it before a heartbeat"
    );
    tokio::time::advance(GATEWAY_HEARTBEAT_INTERVAL).await;
    assert!(
        heartbeat_round(&registry, &mut registration, &manager)
            .await
            .is_break(),
        "exits at once, long before its heartbeat could lapse"
    );
    assert!(!manager.has_connection("held"));
    assert!(held.await.unwrap_err().is_cancelled());
    lapsed.await;
    assert!(!manager.is_accepting());
    assert!(!registry.holds("self"), "the entry is not written back");
    assert_eq!(registry.heartbeats.lock().unwrap().len(), written);
    assert_eq!(
        manager.lease().expired().map(|expired| expired.expiry),
        Some(Expiry::EntryDeleted)
    );
}

#[tokio::test(start_paused = true)]
async fn a_peer_takes_a_gateway_missing_from_the_registry_for_dead_only_once_it_let_its_sockets_go()
{
    let registry = FakeRegistry::default();
    let owner = ConnectionManager::new(UnusedRepo);
    let mut owner_registration = register(&registry, GatewayId::from("owner"), &owner)
        .await
        .unwrap();
    let held = hold_connection(&owner, "held");
    let peer = ConnectionManager::new(UnusedRepo);
    let mut peer_observer = register(&registry, GatewayId::from("peer"), &peer)
        .await
        .unwrap()
        .observer;
    let owner_row = row_of("owner");

    // Its entry deleted before each of the peer's reads, and its heartbeats
    // failing but for one in four, which keeps its lease from lapsing.
    let rounds = (GATEWAY_DEAD_AFTER + MINUTE).as_secs() / GATEWAY_HEARTBEAT_INTERVAL.as_secs();
    let mut owner_exited = false;
    for round in 1..=rounds {
        registry.delete("owner");
        tokio::time::advance(GATEWAY_HEARTBEAT_INTERVAL).await;
        read_registry(&registry, &mut peer_observer, &peer)
            .await
            .unwrap();
        if orphaned(&peer, &owner_row) {
            assert!(
                owner_exited,
                "judged dead while it served, at round {round}"
            );
            assert!(!owner.has_connection("held"));
            assert!(!owner.is_accepting());
        }
        if !owner_exited {
            registry.fail_heartbeats(if round % 4 == 0 {
                Fault::None
            } else {
                Fault::Fail
            });
            owner_exited = heartbeat_round(&registry, &mut owner_registration, &owner)
                .await
                .is_break();
        }
    }
    assert!(owner_exited);
    assert!(orphaned(&peer, &owner_row));
    assert!(held.await.unwrap_err().is_cancelled());
}

#[tokio::test(start_paused = true)]
async fn a_lapsed_gateway_deletes_its_rows_once_and_not_again_as_each_socket_closes() {
    let registry = FakeRegistry::default();
    let repo = Arc::new(CleanupRepo::default());
    let manager = ConnectionManager::with_repo(repo.clone());
    let mut registration = registered(&registry, &manager).await;
    let first = hold_connection(&manager, "first");
    let second = hold_connection(&manager, "second");
    let closed_before = hold_connection(&manager, "closed-before");

    manager.remove_connection("closed-before").await.unwrap();
    assert!(closed_before.await.unwrap_err().is_cancelled());
    let removed = || {
        let mut removed = repo.connections_removed.lock().unwrap().clone();
        removed.sort();
        removed
    };
    assert_eq!(removed(), vec!["closed-before"]);

    registry.fail_heartbeats(Fault::Fail);
    tokio::time::advance(GATEWAY_EVICT_SELF_AFTER).await;
    assert!(
        heartbeat_round(&registry, &mut registration, &manager)
            .await
            .is_break()
    );
    assert!(first.await.unwrap_err().is_cancelled());
    assert!(second.await.unwrap_err().is_cancelled());

    // Each socket's handler wakes to its aborted forwarder and removes it.
    manager.remove_connection("first").await.unwrap();
    manager.remove_connection("second").await.unwrap();
    assert_eq!(
        removed(),
        vec!["closed-before", "first", "second"],
        "deleted by the eviction pass alone"
    );
}

#[tokio::test(start_paused = true)]
async fn a_gateway_back_from_a_pause_exits_without_recording_a_heartbeat() {
    let registry = FakeRegistry::default();
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;
    let held = hold_connection(&manager, "held");

    // No round ran: the process was paused, and others may have taken it
    // for dead meanwhile.
    tokio::time::advance(GATEWAY_EVICT_SELF_AFTER).await;
    assert!(
        heartbeat_round(&registry, &mut registration, &manager)
            .await
            .is_break()
    );

    assert!(!manager.has_connection("held"));
    assert!(held.await.unwrap_err().is_cancelled());
    assert_eq!(
        registry.heartbeats.lock().unwrap().len(),
        1,
        "only the registration's"
    );
    manager.lapsed().await;
}

#[tokio::test(start_paused = true)]
async fn a_lease_found_expired_never_holds_again() {
    let lease = Lease::default();
    assert!(lease.holds(), "an unregistered instance holds no sockets");
    lease.renew(Renewal::now());
    tokio::time::advance(GATEWAY_EVICT_SELF_AFTER - SECOND).await;
    assert!(lease.holds());
    tokio::time::advance(SECOND).await;
    assert!(!lease.holds());

    // A renewal that lands after the check, like a wall clock set back,
    // makes the lapse read short again.
    lease.renew(Renewal::now());
    assert!(!lease.holds());
    assert!(
        lease
            .expired()
            .is_some_and(|expired| expired.lapse >= GATEWAY_EVICT_SELF_AFTER)
    );
}

#[tokio::test(start_paused = true)]
async fn a_lease_a_socket_found_expired_ends_in_an_exit_whatever_the_clock_does_next() {
    let registry = FakeRegistry::default();
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;
    let held = hold_connection(&manager, "held");

    // The wall clock jumps ahead: a socket closing now leaves its row to
    // the lapse, and upgrades are refused.
    manager.lease().renew(Renewal {
        at: Instant::now(),
        unix_millis: unix_millis() - millis(GATEWAY_EVICT_SELF_AFTER),
    });
    assert!(!manager.is_accepting());
    // It steps back before the next round.
    manager.lease().renew(Renewal::now());
    assert!(!manager.is_accepting());

    assert!(
        heartbeat_round(&registry, &mut registration, &manager)
            .await
            .is_break()
    );
    assert!(!manager.has_connection("held"));
    assert!(held.await.unwrap_err().is_cancelled());
    assert_eq!(
        registry.heartbeats.lock().unwrap().len(),
        1,
        "only the registration's"
    );
    manager.lapsed().await;
}

#[tokio::test(start_paused = true)]
async fn a_heartbeat_acknowledged_too_late_still_ends_in_an_exit() {
    let registry = FakeRegistry::default();
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;
    let held = hold_connection(&manager, "held");

    // No round ran for a while, and the one that does is slow to land.
    tokio::time::advance(GATEWAY_EVICT_SELF_AFTER - 5 * SECOND).await;
    registry.fail_heartbeats(Fault::Slow(8 * SECOND));
    assert!(
        heartbeat_round(&registry, &mut registration, &manager)
            .await
            .is_break(),
        "the gap between the heartbeats peers saw may have read as a death"
    );

    assert!(!manager.has_connection("held"));
    assert!(held.await.unwrap_err().is_cancelled());
    assert!(!manager.is_accepting());
}

#[tokio::test(start_paused = true)]
async fn a_hung_registry_bounds_the_round_and_the_lapse_is_still_caught() {
    let registry = FakeRegistry::default();
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;
    let held = hold_connection(&manager, "held");
    registry.fail_heartbeats(Fault::Hang);
    registry.fail_reads(Fault::Hang);

    tokio::time::advance(GATEWAY_EVICT_SELF_AFTER - BACKGROUND_CALL_TIMEOUT).await;
    let started = Instant::now();
    assert!(
        heartbeat_round(&registry, &mut registration, &manager)
            .await
            .is_break()
    );

    assert_eq!(started.elapsed(), BACKGROUND_CALL_TIMEOUT);
    assert!(!manager.has_connection("held"));
    assert!(held.await.unwrap_err().is_cancelled());
}

#[tokio::test(start_paused = true)]
async fn the_heartbeat_runs_every_interval_until_shutdown() {
    let registry = Arc::new(FakeRegistry::default());
    let manager = ConnectionManager::new(UnusedRepo);
    let registration = registered(&registry, &manager).await;
    let (heartbeats, mut heard) = mpsc::unbounded_channel();
    *registry.heard.lock().unwrap() = Some(heartbeats);
    let shutdown = CancellationToken::new();
    let started = Instant::now();

    let heartbeat = tokio::spawn(run_heartbeat(
        registry.clone(),
        registration,
        manager,
        shutdown.clone(),
    ));

    heard.recv().await.unwrap();
    heard.recv().await.unwrap();
    assert_eq!(started.elapsed(), 2 * GATEWAY_HEARTBEAT_INTERVAL);

    shutdown.cancel();
    heartbeat.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn the_heartbeat_stops_once_the_lease_lapses() {
    let registry = Arc::new(FakeRegistry::default());
    let manager = ConnectionManager::new(UnusedRepo);
    let registration = registered(&registry, &manager).await;
    registry.fail_heartbeats(Fault::Fail);
    let lapsed = manager.lapsed();

    let heartbeat = tokio::spawn(run_heartbeat(
        registry.clone(),
        registration,
        manager.clone(),
        CancellationToken::new(),
    ));

    lapsed.await;
    heartbeat.await.unwrap();
    registry.fail_heartbeats(Fault::None);
    assert_eq!(registry.heartbeats.lock().unwrap().len(), 1);
}
