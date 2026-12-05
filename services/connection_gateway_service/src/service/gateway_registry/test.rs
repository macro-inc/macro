use super::*;
use crate::{
    constants::GATEWAY_FORGET_LIMIT_PER_ROUND, model::connection::Connection,
    service::connection::fake::UnusedRepo,
};
use model_entity::EntityType;
use std::sync::{Mutex, atomic::Ordering};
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

/// A snapshot read at [NOW] holding `records`.
fn snapshot(records: Vec<GatewayRecord>) -> RegistrySnapshot {
    RegistrySnapshot::new(NOW, records)
}

fn orphaned_at_read(registry: &RegistrySnapshot, entry: &StoredConnectionEntity) -> bool {
    registry.liveness_at(NOW).is_orphaned(entry)
}

#[test]
fn a_row_of_a_gateway_still_sending_heartbeats_is_live() {
    let registry = snapshot(vec![record("alive", HOUR, 20 * SECOND)]);

    assert!(!orphaned_at_read(
        &registry,
        &row(Some("alive"), 30 * MINUTE)
    ));
}

#[test]
fn a_row_of_a_gateway_silent_past_the_dead_threshold_when_the_registry_was_read_is_orphaned() {
    let registry = snapshot(vec![
        record("dead", HOUR, GATEWAY_DEAD_AFTER),
        record("late", HOUR, GATEWAY_DEAD_AFTER - SECOND),
    ]);

    assert!(orphaned_at_read(&registry, &row(Some("dead"), 30 * MINUTE)));
    assert!(
        !orphaned_at_read(&registry, &row(Some("late"), 30 * MINUTE)),
        "a gateway is live until the threshold passes"
    );
    assert!(
        !registry
            .liveness_at(NOW + millis(GATEWAY_SNAPSHOT_MAX_AGE))
            .is_orphaned(&row(Some("late"), 30 * MINUTE)),
        "death is judged when the registry was read, not later from a cached read: \
         the gateway may have recorded a heartbeat since"
    );
}

#[test]
fn a_row_written_after_the_read_is_not_judged_even_for_a_dead_gateway() {
    let registry = snapshot(vec![record("dead", HOUR, GATEWAY_DEAD_AFTER + MINUTE)]);

    // A gateway back from a lapse takes sockets again only after it
    // recorded a heartbeat, which a read cached from before cannot show.
    assert!(!orphaned_at_read(
        &registry,
        &row(Some("dead"), GATEWAY_CLOCK_SKEW_MARGIN)
    ));
    assert!(orphaned_at_read(
        &registry,
        &row(Some("dead"), GATEWAY_CLOCK_SKEW_MARGIN + SECOND)
    ));
}

#[test]
fn a_stale_snapshot_judges_no_row_orphaned() {
    let registry = snapshot(vec![record("dead", HOUR, GATEWAY_DEAD_AFTER)]);
    let later = NOW + millis(GATEWAY_SNAPSHOT_MAX_AGE) + 1;

    let liveness = registry.liveness_at(later);
    assert!(!liveness.is_fresh());
    assert!(!liveness.is_orphaned(&row(Some("dead"), 30 * MINUTE)));
    assert!(
        !RegistrySnapshot::default()
            .liveness_at(NOW)
            .is_orphaned(&row(None, 30 * MINUTE)),
        "before the first read nothing is known"
    );
}

#[test]
fn a_row_naming_a_gateway_the_registry_lacks_is_orphaned_only_once_it_is_old() {
    let registry = snapshot(vec![record("alive", 2 * HOUR, 20 * SECOND)]);

    assert!(orphaned_at_read(
        &registry,
        &row(
            Some("forgotten"),
            FORGOTTEN_GATEWAY_ROW_MIN_AGE + GATEWAY_CLOCK_SKEW_MARGIN + SECOND
        )
    ));
    assert!(
        !orphaned_at_read(&registry, &row(Some("just-booted"), 2 * MINUTE)),
        "a gateway that registered after the read is not in it yet"
    );
    assert!(
        !orphaned_at_read(&registry, &row(Some("skewed"), 6 * HOUR)),
        "nor is one whose clock runs far behind"
    );
}

#[test]
fn an_entry_without_a_readable_heartbeat_keeps_its_rows_live() {
    let registry = snapshot(vec![GatewayRecord {
        gateway_id: GatewayId::from("unreadable"),
        booted_at: Some(NOW - millis(2 * HOUR)),
        heartbeat_at: None,
    }]);

    assert!(!orphaned_at_read(
        &registry,
        &row(Some("unreadable"), 2 * FORGOTTEN_GATEWAY_ROW_MIN_AGE)
    ));
}

#[test]
fn a_row_from_before_gateways_registered_is_orphaned_once_older_than_every_live_gateway() {
    let unregistered = row(None, 2 * UNREGISTERED_ROW_GRACE);
    let settled = snapshot(vec![
        record("first", UNREGISTERED_ROW_GRACE + MINUTE, 20 * SECOND),
        record("second", UNREGISTERED_ROW_GRACE, 20 * SECOND),
    ]);
    assert!(orphaned_at_read(&settled, &unregistered));

    let rolling_out = snapshot(vec![
        record("settled", 2 * UNREGISTERED_ROW_GRACE, 20 * SECOND),
        record("new", UNREGISTERED_ROW_GRACE - SECOND, 20 * SECOND),
    ]);
    assert!(
        !orphaned_at_read(&rolling_out, &unregistered),
        "an older instance may still hold it while a live one is new"
    );

    let unknown_boot = snapshot(vec![
        record("settled", 2 * UNREGISTERED_ROW_GRACE, 20 * SECOND),
        GatewayRecord {
            booted_at: None,
            ..record("unknown", HOUR, 20 * SECOND)
        },
    ]);
    assert!(
        !orphaned_at_read(&unknown_boot, &unregistered),
        "a live gateway of unknown age may be new"
    );
}

#[test]
fn a_row_from_an_instance_rolled_back_to_before_gateways_registered_stays_live() {
    // Rolled back: every registered gateway died and the instances serving
    // write rows without a gateway again.
    let rolled_back = snapshot(vec![
        record("first", 3 * UNREGISTERED_ROW_GRACE, GATEWAY_DEAD_AFTER),
        record("second", 3 * UNREGISTERED_ROW_GRACE, 2 * GATEWAY_DEAD_AFTER),
    ]);
    assert!(!orphaned_at_read(&rolled_back, &row(None, 10 * MINUTE)));
    assert!(!orphaned_at_read(&rolled_back, &row(None, 4 * HOUR)));

    // Mid rollback, with registered gateways still alive: the rolled back
    // instances' rows are newer than every one of them.
    let mid_rollback = snapshot(vec![record(
        "registered",
        3 * UNREGISTERED_ROW_GRACE,
        20 * SECOND,
    )]);
    assert!(!orphaned_at_read(&mid_rollback, &row(None, 10 * MINUTE)));
    assert!(orphaned_at_read(
        &mid_rollback,
        &row(None, 3 * UNREGISTERED_ROW_GRACE + 2 * MINUTE)
    ));
}

/// What a registry call does instead of succeeding.
#[derive(Debug, Default, Clone, Copy)]
enum Fault {
    #[default]
    None,
    Fail,
    Hang,
}

impl Fault {
    async fn apply(self) -> Result<()> {
        match self {
            Self::None => Ok(()),
            Self::Fail => anyhow::bail!("registry unavailable"),
            Self::Hang => std::future::pending().await,
        }
    }
}

/// An in-memory registry that reports heartbeats and can be made to fail
/// or hang.
#[derive(Default)]
struct FakeRegistry {
    records: Mutex<HashMap<GatewayId, GatewayRecord>>,
    forgotten: Mutex<Vec<GatewayId>>,
    heartbeats: Mutex<Option<mpsc::UnboundedSender<u64>>>,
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
}

#[async_trait]
impl GatewayRegistry for FakeRegistry {
    async fn record_heartbeat(&self, gateway: &GatewayId, booted_at: u64, at: u64) -> Result<()> {
        let fault = *self.heartbeat_fault.lock().unwrap();
        fault.apply().await?;
        self.records.lock().unwrap().insert(
            gateway.clone(),
            GatewayRecord {
                gateway_id: gateway.clone(),
                booted_at: Some(booted_at),
                heartbeat_at: Some(at),
            },
        );
        if let Some(heartbeats) = self.heartbeats.lock().unwrap().as_ref() {
            heartbeats.send(at).ok();
        }
        Ok(())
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

/// A gateway that died moments ago, by the wall clock rounds read.
fn recently_dead(gateway: &str) -> GatewayRecord {
    let now = unix_millis();
    GatewayRecord {
        gateway_id: GatewayId::from(gateway),
        booted_at: Some(now - millis(2 * HOUR)),
        heartbeat_at: Some(now - millis(GATEWAY_DEAD_AFTER + MINUTE)),
    }
}

/// A gateway dead past the forget threshold, by the wall clock.
fn long_dead(gateway: &str) -> GatewayRecord {
    let now = unix_millis();
    GatewayRecord {
        gateway_id: GatewayId::from(gateway),
        booted_at: Some(now - millis(3 * GATEWAY_FORGET_AFTER)),
        heartbeat_at: Some(now - millis(GATEWAY_FORGET_AFTER + MINUTE)),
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

#[tokio::test(start_paused = true)]
async fn registering_records_the_gateway_and_lets_sends_judge_rows() {
    let registry = FakeRegistry::holding(vec![recently_dead("dead")]);
    let manager = ConnectionManager::new(UnusedRepo);
    let dead_row = row_of("dead");
    assert!(
        !orphaned(&manager, &dead_row),
        "nothing is judged before the first read"
    );

    registered(&registry, &manager).await;

    let own = registry.records.lock().unwrap()[&GatewayId::from("self")].clone();
    assert!(own.booted_at.is_some());
    assert_eq!(own.booted_at, own.heartbeat_at);
    assert!(orphaned(&manager, &dead_row));
    assert!(!orphaned(&manager, &row_of("self")));
}

#[tokio::test(start_paused = true)]
async fn registering_needs_the_heartbeat_but_not_the_read() {
    let registry = FakeRegistry::holding(vec![recently_dead("dead")]);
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
    assert!(
        !orphaned(&manager, &row_of("dead")),
        "without a read nothing is judged"
    );
}

#[tokio::test(start_paused = true)]
async fn a_round_forgets_a_bounded_number_of_long_dead_gateways_and_keeps_the_rest() {
    let mut records: Vec<GatewayRecord> = (0..GATEWAY_FORGET_LIMIT_PER_ROUND + 2)
        .map(|n| long_dead(&format!("long-dead-{n}")))
        .collect();
    records.push(recently_dead("dead"));
    records.push(GatewayRecord {
        heartbeat_at: None,
        ..long_dead("unreadable")
    });
    let registry = FakeRegistry::holding(records);
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;

    heartbeat_round(&registry, &mut registration, &manager).await;
    assert_eq!(
        registry.forgotten.lock().unwrap().len(),
        GATEWAY_FORGET_LIMIT_PER_ROUND
    );

    heartbeat_round(&registry, &mut registration, &manager).await;
    assert_eq!(
        registry.forgotten.lock().unwrap().len(),
        GATEWAY_FORGET_LIMIT_PER_ROUND + 2
    );
    assert!(registry.holds("dead"));
    assert!(
        registry.holds("unreadable"),
        "nothing is concluded from a missing time"
    );
    assert!(orphaned(&manager, &row_of("dead")));
}

#[tokio::test(start_paused = true)]
async fn a_failed_round_keeps_the_last_snapshot_and_drops_nothing() {
    let registry = FakeRegistry::holding(vec![recently_dead("dead")]);
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;
    let held = hold_connection(&manager, "held");

    registry.fail_heartbeats(Fault::Fail);
    registry.fail_reads(Fault::Fail);
    tokio::time::advance(GATEWAY_HEARTBEAT_INTERVAL).await;
    heartbeat_round(&registry, &mut registration, &manager).await;

    assert!(orphaned(&manager, &row_of("dead")));
    assert!(
        manager.has_connection("held"),
        "a short lapse cannot have been taken for a death"
    );
    assert!(manager.is_accepting());
    held.abort();
}

#[tokio::test(start_paused = true)]
async fn a_gateway_whose_heartbeat_lapses_drops_its_sockets_and_refuses_new_ones_until_it_recovers()
{
    let registry = FakeRegistry::default();
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;
    let held = hold_connection(&manager, "held");

    registry.fail_heartbeats(Fault::Fail);
    tokio::time::advance(GATEWAY_EVICT_SELF_AFTER - SECOND).await;
    heartbeat_round(&registry, &mut registration, &manager).await;
    assert!(manager.has_connection("held"));
    assert!(manager.is_accepting());

    tokio::time::advance(SECOND).await;
    heartbeat_round(&registry, &mut registration, &manager).await;
    assert!(
        !manager.has_connection("held"),
        "dropped before others can take the gateway for dead"
    );
    assert!(held.await.unwrap_err().is_cancelled());
    assert!(!manager.is_accepting());

    // An upgrade under way when it started refusing.
    let late = hold_connection(&manager, "late");
    registry.fail_heartbeats(Fault::None);
    tokio::time::advance(GATEWAY_HEARTBEAT_INTERVAL).await;
    heartbeat_round(&registry, &mut registration, &manager).await;
    assert!(!manager.has_connection("late"));
    assert!(late.await.unwrap_err().is_cancelled());
    assert!(manager.is_accepting());

    let fresh = hold_connection(&manager, "fresh");
    tokio::time::advance(GATEWAY_HEARTBEAT_INTERVAL).await;
    heartbeat_round(&registry, &mut registration, &manager).await;
    assert!(
        manager.has_connection("fresh"),
        "recovered, it keeps sockets"
    );
    assert_eq!(manager.connection_count.load(Ordering::SeqCst), 1);
    fresh.abort();
}

#[tokio::test(start_paused = true)]
async fn a_gateway_back_from_a_pause_drops_its_sockets() {
    let registry = FakeRegistry::default();
    let manager = ConnectionManager::new(UnusedRepo);
    let mut registration = registered(&registry, &manager).await;
    let held = hold_connection(&manager, "held");

    // No round ran: the process was paused, and others may have taken it
    // for dead meanwhile.
    tokio::time::advance(GATEWAY_EVICT_SELF_AFTER).await;
    heartbeat_round(&registry, &mut registration, &manager).await;

    assert!(!manager.has_connection("held"));
    assert!(held.await.unwrap_err().is_cancelled());
    assert!(manager.is_accepting());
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
    heartbeat_round(&registry, &mut registration, &manager).await;

    assert_eq!(started.elapsed(), 2 * BACKGROUND_CALL_TIMEOUT);
    assert!(!manager.has_connection("held"));
    assert!(held.await.unwrap_err().is_cancelled());
    assert!(!manager.is_accepting());
}

#[tokio::test(start_paused = true)]
async fn the_heartbeat_runs_every_interval_until_shutdown() {
    let registry = Arc::new(FakeRegistry::default());
    let manager = ConnectionManager::new(UnusedRepo);
    let registration = registered(&registry, &manager).await;
    let (heartbeats, mut heard) = mpsc::unbounded_channel();
    *registry.heartbeats.lock().unwrap() = Some(heartbeats);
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
