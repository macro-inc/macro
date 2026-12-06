//! How the observer judges an instance dead across its own reads.

use super::*;

/// Observes `records` with a read that starts at `at` and takes no time.
fn observe_at(
    observer: &mut RegistryObserver,
    at: Instant,
    records: Vec<GatewayRecord>,
) -> RegistrySnapshot {
    observer.observe(at, at, NOW, records)
}

/// Observes `records` with a read every heartbeat interval after `from`,
/// and a last one at `to`, as a heartbeat loop whose reads all succeed.
fn observe_until(
    observer: &mut RegistryObserver,
    from: Instant,
    to: Instant,
    records: impl Fn() -> Vec<GatewayRecord>,
) -> RegistrySnapshot {
    let mut at = from + GATEWAY_HEARTBEAT_INTERVAL;
    while at < to {
        observe_at(observer, at, records());
        at += GATEWAY_HEARTBEAT_INTERVAL;
    }
    observe_at(observer, to, records())
}

fn dead_in(snapshot: &RegistrySnapshot) -> Vec<String> {
    let mut dead: Vec<String> = snapshot.dead.iter().map(|g| g.0.clone()).collect();
    dead.sort();
    dead
}

#[test]
fn a_gateway_is_dead_once_its_heartbeat_has_not_changed_for_the_dead_threshold() {
    let mut observer = RegistryObserver::default();
    let start = Instant::now();
    let silent = || vec![record("silent", HOUR, MINUTE)];

    observe_at(&mut observer, start, silent());
    let before = observe_at(&mut observer, start + GATEWAY_DEAD_AFTER - SECOND, silent());
    assert!(dead_in(&before).is_empty());

    let after = observe_at(&mut observer, start + GATEWAY_DEAD_AFTER, silent());
    assert_eq!(dead_in(&after), vec!["silent"]);
}

#[test]
fn a_new_heartbeat_restarts_the_count_whatever_the_clocks_say() {
    let mut observer = RegistryObserver::default();
    let start = Instant::now();

    // A heartbeat days old by the reader's wall clock is only a heartbeat
    // first seen now.
    observe_at(
        &mut observer,
        start,
        vec![record("alive", HOUR, 5 * 24 * HOUR)],
    );
    let renewed = observe_at(
        &mut observer,
        start + GATEWAY_DEAD_AFTER - SECOND,
        vec![record("alive", HOUR, 5 * 24 * HOUR - SECOND)],
    );
    assert!(dead_in(&renewed).is_empty());

    let later = observe_at(
        &mut observer,
        start + 2 * GATEWAY_DEAD_AFTER - 2 * SECOND,
        vec![record("alive", HOUR, 5 * 24 * HOUR - SECOND)],
    );
    assert!(dead_in(&later).is_empty());
}

#[test]
fn losing_its_entry_restarts_the_count_from_the_read_that_found_it_missing() {
    let mut observer = RegistryObserver::default();
    let start = Instant::now();
    let seen = record("deleted", HOUR, MINUTE);

    observe_at(&mut observer, start, vec![seen.clone()]);
    let missing_since = start + MINUTE;
    observe_at(&mut observer, missing_since, vec![]);

    let deadline = observe_until(
        &mut observer,
        missing_since,
        start + GATEWAY_DEAD_AFTER,
        Vec::new,
    );
    assert!(
        dead_in(&deadline).is_empty(),
        "a heartbeat written before the entry went missing is gone with it"
    );
    let dead = observe_until(
        &mut observer,
        start + GATEWAY_DEAD_AFTER,
        missing_since + GATEWAY_DEAD_AFTER,
        Vec::new,
    );
    assert_eq!(dead_in(&dead), vec!["deleted"]);

    // Written back with the heartbeat it had: still no new heartbeat.
    let back = observe_at(
        &mut observer,
        missing_since + GATEWAY_DEAD_AFTER + MINUTE,
        vec![seen],
    );
    assert_eq!(dead_in(&back), vec!["deleted"]);

    let renewed = observe_at(
        &mut observer,
        missing_since + GATEWAY_DEAD_AFTER + 2 * MINUTE,
        vec![record("deleted", HOUR, SECOND)],
    );
    assert!(dead_in(&renewed).is_empty());
}

#[test]
fn a_gateway_judged_dead_stays_dead_once_its_entry_is_deleted() {
    let mut observer = RegistryObserver::default();
    let start = Instant::now();

    observe_at(&mut observer, start, vec![record("forgotten", HOUR, HOUR)]);
    let dead = observe_at(
        &mut observer,
        start + GATEWAY_DEAD_AFTER,
        vec![record("forgotten", HOUR, HOUR)],
    );
    assert_eq!(dead_in(&dead), vec!["forgotten"]);

    let deleted = observe_at(&mut observer, start + GATEWAY_DEAD_AFTER + MINUTE, vec![]);
    assert_eq!(dead_in(&deleted), vec!["forgotten"]);

    // Nor do failed reads restart its count: only a new heartbeat would.
    let after_gap = observe_at(
        &mut observer,
        start + GATEWAY_DEAD_AFTER + 10 * MINUTE,
        vec![],
    );
    assert_eq!(dead_in(&after_gap), vec!["forgotten"]);

    let mut observer = RegistryObserver::default();
    observe_at(&mut observer, start, vec![record("forgotten", HOUR, HOUR)]);
    observe_at(
        &mut observer,
        start + GATEWAY_DEAD_AFTER,
        vec![record("forgotten", HOUR, HOUR)],
    );
    let deleted_in_a_gap = observe_at(
        &mut observer,
        start + GATEWAY_DEAD_AFTER + 10 * MINUTE,
        vec![],
    );
    assert_eq!(dead_in(&deleted_in_a_gap), vec!["forgotten"]);
}

#[test]
fn absence_counts_only_across_reads_with_no_gap_between_them() {
    let mut observer = RegistryObserver::default();
    let start = Instant::now();
    observe_at(&mut observer, start, vec![record("live", HOUR, SECOND)]);
    let missing_since = start + GATEWAY_HEARTBEAT_INTERVAL;
    observe_at(&mut observer, missing_since, vec![]);

    // Reads fail for six minutes. Meanwhile the instance wrote its entry
    // back, and it was deleted again before the next good read: nothing
    // says it was missing all along.
    let recovered = missing_since + 6 * MINUTE;
    let after_gap = observe_at(&mut observer, recovered, vec![]);
    assert!(dead_in(&after_gap).is_empty());

    let before_deadline = observe_until(
        &mut observer,
        recovered,
        recovered + GATEWAY_DEAD_AFTER - SECOND,
        Vec::new,
    );
    assert!(dead_in(&before_deadline).is_empty());
    let dead = observe_at(&mut observer, recovered + GATEWAY_DEAD_AFTER, vec![]);
    assert_eq!(dead_in(&dead), vec!["live"]);

    // Reads as far apart as a slow round makes them still count.
    let mut observer = RegistryObserver::default();
    observe_at(&mut observer, start, vec![record("live", HOUR, SECOND)]);
    let mut at = start;
    let mut snapshot = observe_at(&mut observer, at, vec![]);
    while at < start + GATEWAY_DEAD_AFTER {
        at += GATEWAY_READ_GAP_LIMIT;
        snapshot = observe_at(&mut observer, at, vec![]);
    }
    assert_eq!(dead_in(&snapshot), vec!["live"]);
}

#[test]
fn a_gateway_found_missing_by_the_first_read_after_failed_ones_is_watched_from_that_read() {
    let mut observer = RegistryObserver::default();
    let start = Instant::now();
    observe_at(&mut observer, start, vec![record("live", HOUR, SECOND)]);

    // Six minutes of failed reads, and the first to succeed finds the entry
    // deleted: whatever heartbeats the instance wrote meanwhile went with it.
    let recovered = start + 6 * MINUTE;
    let missing = observe_at(&mut observer, recovered, vec![]);
    assert!(dead_in(&missing).is_empty());

    let before_deadline = observe_until(
        &mut observer,
        recovered,
        recovered + GATEWAY_DEAD_AFTER - SECOND,
        Vec::new,
    );
    assert!(dead_in(&before_deadline).is_empty());
    let dead = observe_at(&mut observer, recovered + GATEWAY_DEAD_AFTER, vec![]);
    assert_eq!(dead_in(&dead), vec!["live"]);
}

#[test]
fn an_entry_unreadable_and_then_missing_is_watched_from_the_read_that_found_it_missing() {
    let mut observer = RegistryObserver::default();
    let start = Instant::now();
    observe_at(
        &mut observer,
        start,
        vec![GatewayRecord {
            heartbeat_at: None,
            ..record("unreadable", HOUR, HOUR)
        }],
    );

    let missing_since = start + HOUR;
    let missing = observe_at(&mut observer, missing_since, vec![]);
    assert!(dead_in(&missing).is_empty());
    let dead = observe_until(
        &mut observer,
        missing_since,
        missing_since + GATEWAY_DEAD_AFTER,
        Vec::new,
    );
    assert_eq!(dead_in(&dead), vec!["unreadable"]);
}

#[test]
fn a_gateway_heard_of_and_missing_from_the_next_read_is_dead_after_the_threshold() {
    let mut observer = RegistryObserver::default();
    let start = Instant::now();

    observer.hear(ids(&["gone", "registered-since"]));
    let first = observe_at(
        &mut observer,
        start,
        vec![record("registered-since", MINUTE, SECOND)],
    );
    assert!(dead_in(&first).is_empty());

    let later = observe_until(&mut observer, start, start + GATEWAY_DEAD_AFTER, || {
        vec![record("registered-since", MINUTE, SECOND)]
    });
    assert_eq!(
        dead_in(&later),
        vec!["gone", "registered-since"],
        "neither sent a new heartbeat"
    );

    let renewed = observe_at(
        &mut observer,
        start + GATEWAY_DEAD_AFTER + SECOND,
        vec![record("registered-since", MINUTE, Duration::ZERO)],
    );
    assert_eq!(dead_in(&renewed), vec!["gone"]);
}

#[test]
fn an_unreadable_heartbeat_is_never_judged_dead() {
    let mut observer = RegistryObserver::default();
    let start = Instant::now();
    let unreadable = || {
        vec![GatewayRecord {
            heartbeat_at: None,
            ..record("unreadable", HOUR, HOUR)
        }]
    };

    observe_at(&mut observer, start, unreadable());
    let later = observe_at(&mut observer, start + GATEWAY_FORGET_AFTER, unreadable());
    assert!(dead_in(&later).is_empty());

    // Nor one judged dead before its heartbeat stopped reading.
    let mut observer = RegistryObserver::default();
    let stale = || vec![record("stale", HOUR, HOUR)];
    observe_at(&mut observer, start, stale());
    let dead = observe_at(&mut observer, start + GATEWAY_DEAD_AFTER, stale());
    assert_eq!(dead_in(&dead), vec!["stale"]);
    let unread = observe_at(
        &mut observer,
        start + GATEWAY_DEAD_AFTER + MINUTE,
        vec![GatewayRecord {
            heartbeat_at: None,
            ..record("stale", HOUR, HOUR)
        }],
    );
    assert!(dead_in(&unread).is_empty());
}

#[test]
fn a_gateway_missing_for_a_day_is_forgotten_and_heard_of_afresh() {
    let mut observer = RegistryObserver::default();
    let start = Instant::now();
    observer.hear(ids(&["gone"]));
    observe_at(&mut observer, start, vec![]);

    let forgotten = observe_at(&mut observer, start + GATEWAY_FORGET_AFTER, vec![]);
    assert!(dead_in(&forgotten).is_empty());

    observer.hear(ids(&["gone"]));
    let heard_again = observe_at(&mut observer, start + GATEWAY_FORGET_AFTER + MINUTE, vec![]);
    assert!(dead_in(&heard_again).is_empty());
}

#[test]
fn hearing_of_gateways_is_bounded() {
    let mut observer = RegistryObserver::default();

    observer.hear((0..2 * GATEWAY_HEARD_OF_CAPACITY).map(|n| GatewayId(format!("gateway-{n}"))));
    assert_eq!(observer.heard_of.len(), GATEWAY_HEARD_OF_CAPACITY);

    // Each read takes in a bounded number, up to a bound on all it watches.
    let start = Instant::now();
    let mut reads = 0;
    loop {
        observe_at(
            &mut observer,
            start + reads * GATEWAY_HEARTBEAT_INTERVAL,
            vec![],
        );
        reads += 1;
        let before = observer.seen.len();
        observer
            .hear((0..GATEWAY_HEARD_OF_CAPACITY).map(|n| GatewayId(format!("read-{reads}-{n}"))));
        if observer.heard_of.is_empty() {
            assert_eq!(before, GATEWAY_OBSERVED_CAPACITY);
            break;
        }
        assert!(reads < 64, "never reached the bound");
    }
    observe_at(
        &mut observer,
        start + reads * GATEWAY_HEARTBEAT_INTERVAL,
        vec![],
    );
    assert_eq!(observer.seen.len(), GATEWAY_OBSERVED_CAPACITY);
}

#[test]
fn registry_entries_past_the_bound_are_not_watched() {
    let mut observer = RegistryObserver::default();
    let start = Instant::now();
    let entries = |count: usize| -> Vec<GatewayRecord> {
        (0..count)
            .map(|n| record(&format!("gateway-{n}"), HOUR, HOUR))
            .collect()
    };

    observer.hear(ids(&["heard-of-before"]));
    observe_at(&mut observer, start, entries(GATEWAY_OBSERVED_CAPACITY + 1));
    assert_eq!(observer.seen.len(), GATEWAY_OBSERVED_CAPACITY);
    observer.hear(ids(&["heard-of-after"]));
    assert!(observer.heard_of.is_empty());

    let later = observe_until(&mut observer, start, start + GATEWAY_DEAD_AFTER, || {
        entries(GATEWAY_OBSERVED_CAPACITY + 1)
    });
    assert_eq!(later.dead.len(), GATEWAY_OBSERVED_CAPACITY);
    assert_eq!(later.gateways.len(), GATEWAY_OBSERVED_CAPACITY + 1);
}

#[test]
fn at_the_bound_instances_the_registry_holds_take_the_place_of_dead_ones_it_lost() {
    let mut observer = RegistryObserver::default();
    let start = Instant::now();
    let entries = |prefix: &str, count: usize| -> Vec<GatewayRecord> {
        (0..count)
            .map(|n| record(&format!("{prefix}-{n}"), HOUR, HOUR))
            .collect()
    };
    let watched = |observer: &RegistryObserver, prefix: &str| {
        observer
            .seen
            .keys()
            .filter(|gateway| gateway.0.starts_with(prefix))
            .count()
    };

    // A full bound: instances that stop, and one heard of that is missing
    // but not yet dead.
    let full = GATEWAY_OBSERVED_CAPACITY - 1;
    let all_dead = start + GATEWAY_DEAD_AFTER;
    observe_until(&mut observer, start, all_dead, || entries("stopped", full));
    observer.hear(ids(&["heard-of"]));
    let heard_at = all_dead + GATEWAY_HEARTBEAT_INTERVAL;
    let snapshot = observe_at(&mut observer, heard_at, entries("stopped", full));
    assert_eq!(snapshot.dead.len(), full);
    assert_eq!(observer.seen.len(), GATEWAY_OBSERVED_CAPACITY);

    // Their entries are forgotten as new instances register: the new ones
    // take the dead ones' places, and the one not yet dead keeps its own.
    let snapshot = observe_at(
        &mut observer,
        heard_at + GATEWAY_HEARTBEAT_INTERVAL,
        entries("registered", GATEWAY_OBSERVED_CAPACITY),
    );
    assert_eq!(observer.seen.len(), GATEWAY_OBSERVED_CAPACITY);
    assert_eq!(watched(&observer, "stopped-"), 0);
    assert!(observer.seen.contains_key(&GatewayId::from("heard-of")));
    assert_eq!(watched(&observer, "registered-"), full);
    assert!(snapshot.dead.is_empty());
}
