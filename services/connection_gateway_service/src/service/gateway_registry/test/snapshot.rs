//! Which rows a registry snapshot calls orphaned, and which entries it forgets.

use super::*;

#[test]
fn a_row_of_a_gateway_still_sending_heartbeats_is_live() {
    let registry = snapshot(vec![record("alive", HOUR, 20 * SECOND)], &[]);

    assert!(!orphaned_in(&registry, &row(Some("alive"), 30 * MINUTE)));
}

#[test]
fn a_row_of_a_gateway_judged_dead_is_orphaned_unless_written_around_the_read() {
    let registry = snapshot(vec![record("dead", HOUR, 10 * MINUTE)], &["dead"]);

    assert!(orphaned_in(&registry, &row(Some("dead"), 30 * MINUTE)));
    assert!(
        !orphaned_in(
            &registry,
            &row(Some("dead"), GATEWAY_CLOCK_SKEW_MARGIN - SECOND)
        ),
        "a row written about when the registry was read is not judged by it"
    );
    assert!(
        !orphaned_in(&registry, &pinged(row(Some("dead"), 30 * MINUTE), SECOND)),
        "nor is one pinged then"
    );
}

#[test]
fn a_row_of_a_gateway_the_snapshot_does_not_know_is_live_and_noted() {
    let registry = snapshot(
        vec![record("alive", HOUR, SECOND), record("dead", HOUR, HOUR)],
        &["dead", "forgotten"],
    );

    let registered_since = row(Some("new"), 30 * MINUTE);
    assert!(!orphaned_in(&registry, &registered_since));
    assert_eq!(
        registry.unknown_gateway(&registered_since),
        Some(&GatewayId::from("new"))
    );
    for known in ["alive", "dead", "forgotten"] {
        assert_eq!(registry.unknown_gateway(&row(Some(known), HOUR)), None);
    }
    assert_eq!(registry.unknown_gateway(&row(None, HOUR)), None);
}

#[tokio::test(start_paused = true)]
async fn a_stale_snapshot_or_none_judges_nothing() {
    let registry = snapshot(vec![record("dead", HOUR, HOUR)], &["dead"]);
    let entry = row(Some("dead"), 30 * MINUTE);
    assert!(orphaned_in(&registry, &entry));

    tokio::time::advance(GATEWAY_SNAPSHOT_MAX_AGE + SECOND).await;
    assert!(!registry.liveness().is_fresh());
    assert!(!orphaned_in(&registry, &entry));

    let unread = RegistrySnapshot::default();
    assert!(!unread.liveness().is_fresh());
    assert!(!orphaned_in(&unread, &entry));
}

#[test]
fn a_row_naming_no_gateway_is_never_orphaned() {
    // Every live instance up for days and every other one dead: nothing says
    // an instance of the version before registration no longer runs.
    let registry = snapshot(
        vec![
            record("old", 3 * 24 * HOUR, SECOND),
            record("dead", 5 * 24 * HOUR, 4 * 24 * HOUR),
        ],
        &["dead"],
    );

    assert!(!orphaned_in(&registry, &row(None, 9 * 24 * HOUR)));
    assert!(orphaned_in(&registry, &row(Some("dead"), 9 * 24 * HOUR)));
}

#[test]
fn only_gateways_judged_dead_with_a_heartbeat_a_day_old_are_forgotten() {
    let mut records: Vec<GatewayRecord> = (0..GATEWAY_FORGET_LIMIT_PER_ROUND + 2)
        .map(|n| {
            record(
                &format!("long-dead-{n}"),
                3 * GATEWAY_FORGET_AFTER,
                GATEWAY_FORGET_AFTER,
            )
        })
        .collect();
    records.extend([
        record("recently-dead", 2 * HOUR, HOUR),
        // A reader whose clock runs a day fast sees an old heartbeat, but
        // the gateway is not judged dead.
        record("alive", 3 * GATEWAY_FORGET_AFTER, 2 * GATEWAY_FORGET_AFTER),
        GatewayRecord {
            heartbeat_at: None,
            ..record("unreadable", 3 * GATEWAY_FORGET_AFTER, GATEWAY_FORGET_AFTER)
        },
    ]);
    let mut dead: Vec<String> = (0..GATEWAY_FORGET_LIMIT_PER_ROUND + 2)
        .map(|n| format!("long-dead-{n}"))
        .collect();
    dead.extend(["recently-dead".to_owned(), "unreadable".to_owned()]);
    let registry = snapshot(
        records,
        &dead.iter().map(String::as_str).collect::<Vec<_>>(),
    );

    let forgettable = registry.forgettable();

    assert_eq!(forgettable.len(), GATEWAY_FORGET_LIMIT_PER_ROUND);
    assert!(
        forgettable
            .iter()
            .all(|(gateway, _)| gateway.0.starts_with("long-dead-"))
    );
}
