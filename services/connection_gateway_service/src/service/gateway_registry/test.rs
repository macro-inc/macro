use super::*;
use crate::{
    model::{connection::Connection, tracking::EntityConnectionExt},
    service::connection::fake::{CleanupRepo, UnusedRepo},
};
use model_entity::EntityType;
use std::sync::atomic::Ordering;
use tokio::sync::mpsc;

const NOW: u64 = 10 * 24 * 60 * 60 * 1000;

const SECOND: Duration = Duration::from_secs(1);
const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);

fn record(gateway: &str, booted_ago: Duration, heartbeat_ago: Duration) -> GatewayRecord {
    GatewayRecord {
        gateway_id: GatewayId::from(gateway),
        booted_at: Some(NOW - millis(booted_ago)),
        heartbeat_at: Some(NOW - millis(heartbeat_ago)),
    }
}

fn row(gateway: Option<&str>, created_ago: Duration) -> StoredConnectionEntity {
    StoredConnectionEntity {
        pk: "#document#document-id".to_owned(),
        sk: "connection-id".to_owned(),
        entity_type: EntityType::Document,
        entity_id: "document-id".to_owned(),
        connection_id: "connection-id".to_owned(),
        created_at: NOW - millis(created_ago),
        user_id: "macro|viewer@example.com".to_owned(),
        last_ping: None,
        gateway_id: gateway.map(GatewayId::from),
    }
}

fn pinged(entry: StoredConnectionEntity, pinged_ago: Duration) -> StoredConnectionEntity {
    StoredConnectionEntity {
        last_ping: Some(NOW - millis(pinged_ago)),
        ..entry
    }
}

fn ids(gateways: &[&str]) -> HashSet<GatewayId> {
    gateways.iter().copied().map(GatewayId::from).collect()
}

/// A snapshot read just now, at [NOW] by the wall clock, holding `records`
/// and judging `dead` dead.
fn snapshot(records: Vec<GatewayRecord>, dead: &[&str]) -> RegistrySnapshot {
    RegistrySnapshot::new(Instant::now(), NOW, records, ids(dead))
}

fn orphaned_in(snapshot: &RegistrySnapshot, entry: &StoredConnectionEntity) -> bool {
    snapshot.liveness().is_orphaned(entry)
}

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

/// What a registry call does instead of succeeding at once.
#[derive(Debug, Default, Clone, Copy)]
enum Fault {
    #[default]
    None,
    Fail,
    Hang,
    /// Succeeds after this long.
    Slow(Duration),
}

impl Fault {
    async fn apply(self) -> Result<()> {
        match self {
            Self::None => Ok(()),
            Self::Fail => anyhow::bail!("registry unavailable"),
            Self::Hang => std::future::pending().await,
            Self::Slow(delay) => {
                tokio::time::sleep(delay).await;
                Ok(())
            }
        }
    }
}

/// An in-memory registry that reports heartbeats and can be made to fail,
/// hang or lag.
#[derive(Default)]
struct FakeRegistry {
    records: Mutex<HashMap<GatewayId, GatewayRecord>>,
    forgotten: Mutex<Vec<GatewayId>>,
    heartbeats: Mutex<Vec<u64>>,
    heard: Mutex<Option<mpsc::UnboundedSender<u64>>>,
    heartbeat_fault: Mutex<Fault>,
    read_fault: Mutex<Fault>,
}

impl FakeRegistry {
    fn holding(records: Vec<GatewayRecord>) -> Self {
        let registry = Self::default();
        *registry.records.lock().unwrap() = records
            .into_iter()
            .map(|record| (record.gateway_id.clone(), record))
            .collect();
        registry
    }

    fn fail_heartbeats(&self, fault: Fault) {
        *self.heartbeat_fault.lock().unwrap() = fault;
    }

    fn fail_reads(&self, fault: Fault) {
        *self.read_fault.lock().unwrap() = fault;
    }

    fn holds(&self, gateway: &str) -> bool {
        self.records
            .lock()
            .unwrap()
            .contains_key(&GatewayId::from(gateway))
    }

    fn write_heartbeat(&self, gateway: &GatewayId, booted_at: u64, at: u64) {
        self.insert(GatewayRecord {
            gateway_id: gateway.clone(),
            booted_at: Some(booted_at),
            heartbeat_at: Some(at),
        });
        self.heartbeats.lock().unwrap().push(at);
        if let Some(heard) = self.heard.lock().unwrap().as_ref() {
            heard.send(at).ok();
        }
    }

    fn delete(&self, gateway: &str) {
        self.records
            .lock()
            .unwrap()
            .remove(&GatewayId::from(gateway));
    }

    fn insert(&self, record: GatewayRecord) {
        self.records
            .lock()
            .unwrap()
            .insert(record.gateway_id.clone(), record);
    }
}

#[async_trait]
impl GatewayRegistry for FakeRegistry {
    async fn register(&self, gateway: &GatewayId, booted_at: u64) -> Result<()> {
        let fault = *self.heartbeat_fault.lock().unwrap();
        fault.apply().await?;
        self.write_heartbeat(gateway, booted_at, booted_at);
        Ok(())
    }

    async fn record_heartbeat(
        &self,
        gateway: &GatewayId,
        booted_at: u64,
        at: u64,
    ) -> Result<Recorded> {
        let fault = *self.heartbeat_fault.lock().unwrap();
        fault.apply().await?;
        if !self.records.lock().unwrap().contains_key(gateway) {
            return Ok(Recorded::EntryDeleted);
        }
        self.write_heartbeat(gateway, booted_at, at);
        Ok(Recorded::Held)
    }

    async fn gateways(&self) -> Result<Vec<GatewayRecord>> {
        let fault = *self.read_fault.lock().unwrap();
        fault.apply().await?;
        Ok(self.records.lock().unwrap().values().cloned().collect())
    }

    async fn forget(&self, gateway: &GatewayId, heartbeat_at: u64) -> Result<()> {
        let mut records = self.records.lock().unwrap();
        if records
            .get(gateway)
            .is_some_and(|record| record.heartbeat_at == Some(heartbeat_at))
        {
            records.remove(gateway);
            self.forgotten.lock().unwrap().push(gateway.clone());
        }
        Ok(())
    }
}

/// A gateway whose last heartbeat was `ago`, by the wall clock rounds read.
fn silent_for(gateway: &str, ago: Duration) -> GatewayRecord {
    let now = unix_millis();
    GatewayRecord {
        gateway_id: GatewayId::from(gateway),
        booted_at: Some(now - millis(ago + HOUR)),
        heartbeat_at: Some(now - millis(ago)),
    }
}

/// A row `gateway` wrote half an hour ago by the wall clock.
fn row_of(gateway: &str) -> StoredConnectionEntity {
    StoredConnectionEntity {
        created_at: unix_millis() - millis(30 * MINUTE),
        ..row(Some(gateway), Duration::ZERO)
    }
}

fn orphaned(manager: &ConnectionManager, entry: &StoredConnectionEntity) -> bool {
    !manager.partition_orphaned(vec![entry]).orphaned.is_empty()
}

/// Gives `manager` a socket `id`, and returns the task writing to it.
fn hold_connection(manager: &ConnectionManager, id: &str) -> tokio::task::JoinHandle<()> {
    let (sender, _receiver) = mpsc::channel(1);
    let forwarder = tokio::spawn(std::future::pending::<()>());
    manager.connections.insert(
        id.to_owned(),
        Connection {
            sender,
            abort_handle: forwarder.abort_handle(),
        },
    );
    manager.connection_count.fetch_add(1, Ordering::SeqCst);
    forwarder
}

/// Registers "self" in `registry`, read for `manager`.
async fn registered(registry: &FakeRegistry, manager: &ConnectionManager) -> Registration {
    register(registry, GatewayId::from("self"), manager)
        .await
        .unwrap()
}

/// Runs a heartbeat round every interval for `period`, each of which must
/// carry on.
async fn rounds_for(
    registry: &FakeRegistry,
    registration: &mut Registration,
    manager: &ConnectionManager,
    period: Duration,
) {
    for _ in 0..period.as_secs() / GATEWAY_HEARTBEAT_INTERVAL.as_secs() {
        tokio::time::advance(GATEWAY_HEARTBEAT_INTERVAL).await;
        assert!(
            heartbeat_round(registry, registration, manager)
                .await
                .is_continue()
        );
    }
}

/// Whether `manager`, backed by `repo`, refuses a new socket outright: the
/// add fails, the connection is neither held nor counted nor given a row,
/// and the forwarder it was handed is cancelled.
async fn refuses_a_socket(manager: &ConnectionManager, repo: &CleanupRepo) -> bool {
    let (sender, _receiver) = mpsc::channel(1);
    let forwarder = tokio::spawn(std::future::pending::<()>());
    let abort = forwarder.abort_handle();
    let held = manager.connection_count.load(Ordering::SeqCst);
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
    // A cancelled forwarder ends at once, before paused time moves.
    let cancelled = tokio::time::timeout(SECOND, forwarder)
        .await
        .is_ok_and(|ended| ended.is_err_and(|error| error.is_cancelled()));
    abort.abort();
    added.is_err()
        && !manager.has_connection("new-connection")
        && manager.connection_count.load(Ordering::SeqCst) == held
        && !inserted(repo).contains(&"new-connection".to_owned())
        && cancelled
}

/// The connection ids `repo` has written a new socket's row for.
fn inserted(repo: &CleanupRepo) -> Vec<String> {
    repo.connections_inserted.lock().unwrap().clone()
}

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

impl ConnectionManager {
    fn liveness_is_fresh(&self) -> bool {
        self.partition_orphaned(Vec::new()).snapshot_fresh
    }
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
                        .map(|_| id)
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
    assert_eq!(manager.lease().expiry(), Expiry::HeartbeatLapsed);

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
    assert_eq!(manager.lease().expiry(), Expiry::EntryDeleted);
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
    assert!(lease.expired() >= Some(GATEWAY_EVICT_SELF_AFTER));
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
