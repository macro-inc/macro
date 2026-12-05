use super::*;
use crate::{model::connection::Connection, service::connection::fake::UnusedRepo};
use model_entity::EntityType;
use std::sync::Mutex;
use tokio::sync::mpsc;

const NOW: u64 = 10 * 24 * 60 * 60 * 1000;

fn record(gateway: &str, booted_ago: Duration, heartbeat_ago: Duration) -> GatewayRecord {
    GatewayRecord {
        gateway_id: GatewayId::from(gateway),
        booted_at: NOW - millis(booted_ago),
        heartbeat_at: NOW - millis(heartbeat_ago),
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

/// A snapshot read just now holding `records`.
fn snapshot(records: Vec<GatewayRecord>) -> RegistrySnapshot {
    RegistrySnapshot::new(NOW, records)
}

const SECOND: Duration = Duration::from_secs(1);
const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);

#[test]
fn a_row_of_a_gateway_still_sending_heartbeats_is_live() {
    let registry = snapshot(vec![record("alive", HOUR, 20 * SECOND)]);

    assert!(
        !registry
            .liveness_at(NOW)
            .is_orphaned(&row(Some("alive"), 30 * MINUTE))
    );
}

#[test]
fn a_row_of_a_gateway_silent_past_the_dead_threshold_is_orphaned() {
    let registry = snapshot(vec![
        record("alive", HOUR, 20 * SECOND),
        record("dead", HOUR, GATEWAY_DEAD_AFTER),
        record("late", HOUR, GATEWAY_DEAD_AFTER - SECOND),
    ]);
    let liveness = registry.liveness_at(NOW);

    assert!(liveness.is_orphaned(&row(Some("dead"), 30 * MINUTE)));
    assert!(
        !liveness.is_orphaned(&row(Some("late"), 30 * MINUTE)),
        "a gateway is live until the threshold passes"
    );
}

#[test]
fn a_stale_snapshot_judges_no_row_orphaned() {
    let registry = snapshot(vec![record("dead", HOUR, GATEWAY_DEAD_AFTER)]);
    let later = NOW + millis(GATEWAY_SNAPSHOT_MAX_AGE) + 1;

    assert!(
        !registry
            .liveness_at(later)
            .is_orphaned(&row(Some("dead"), 30 * MINUTE))
    );
    assert!(
        !RegistrySnapshot::default()
            .liveness_at(NOW)
            .is_orphaned(&row(None, 30 * MINUTE)),
        "before the first read nothing is known"
    );
}

#[test]
fn a_row_naming_a_gateway_the_registry_forgot_is_orphaned_unless_it_is_newer_than_the_read() {
    let registry = snapshot(vec![record("alive", 2 * HOUR, 20 * SECOND)]);
    let liveness = registry.liveness_at(NOW);

    assert!(liveness.is_orphaned(&row(Some("forgotten"), 2 * MINUTE)));
    assert!(
        !liveness.is_orphaned(&row(Some("just-booted"), GATEWAY_CLOCK_SKEW_MARGIN)),
        "a gateway that registered after the read is not in it yet"
    );
}

#[test]
fn a_row_from_before_gateways_registered_is_orphaned_once_a_live_one_outlasts_the_grace() {
    let unregistered = row(None, 10 * MINUTE);

    let rolling_out = snapshot(vec![record(
        "new",
        UNREGISTERED_ROW_GRACE - SECOND,
        20 * SECOND,
    )]);
    assert!(
        !rolling_out.liveness_at(NOW).is_orphaned(&unregistered),
        "an older instance may still hold it mid rollout"
    );

    let rolled_out = snapshot(vec![
        record("new", UNREGISTERED_ROW_GRACE - SECOND, 20 * SECOND),
        record("settled", UNREGISTERED_ROW_GRACE, 20 * SECOND),
    ]);
    assert!(rolled_out.liveness_at(NOW).is_orphaned(&unregistered));

    let only_dead_settled = snapshot(vec![
        record("new", UNREGISTERED_ROW_GRACE - SECOND, 20 * SECOND),
        record("settled", 2 * UNREGISTERED_ROW_GRACE, GATEWAY_DEAD_AFTER),
    ]);
    assert!(
        !only_dead_settled
            .liveness_at(NOW)
            .is_orphaned(&unregistered),
        "a rollback to unregistered instances leaves only dead registered ones"
    );
}

/// An in-memory registry that counts heartbeats and can be made to fail.
#[derive(Default)]
struct FakeRegistry {
    records: Mutex<HashMap<GatewayId, GatewayRecord>>,
    forgotten: Mutex<Vec<GatewayId>>,
    heartbeats: Mutex<Option<mpsc::UnboundedSender<u64>>>,
    failing: Mutex<bool>,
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

    fn fail(&self, failing: bool) {
        *self.failing.lock().unwrap() = failing;
    }

    fn check(&self) -> Result<()> {
        if *self.failing.lock().unwrap() {
            anyhow::bail!("registry unavailable");
        }
        Ok(())
    }
}

#[async_trait]
impl GatewayRegistry for FakeRegistry {
    async fn record_heartbeat(&self, gateway: &GatewayId, at: u64) -> Result<()> {
        self.check()?;
        self.records
            .lock()
            .unwrap()
            .entry(gateway.clone())
            .and_modify(|record| record.heartbeat_at = at)
            .or_insert_with(|| GatewayRecord {
                gateway_id: gateway.clone(),
                booted_at: at,
                heartbeat_at: at,
            });
        if let Some(heartbeats) = self.heartbeats.lock().unwrap().as_ref() {
            heartbeats.send(at).ok();
        }
        Ok(())
    }

    async fn gateways(&self) -> Result<Vec<GatewayRecord>> {
        self.check()?;
        Ok(self.records.lock().unwrap().values().cloned().collect())
    }

    async fn forget(&self, record: &GatewayRecord) -> Result<()> {
        self.check()?;
        self.records.lock().unwrap().remove(&record.gateway_id);
        self.forgotten
            .lock()
            .unwrap()
            .push(record.gateway_id.clone());
        Ok(())
    }
}

/// A gateway that died just now, by the wall clock the round reads.
fn recently_dead(gateway: &str) -> GatewayRecord {
    let now = unix_millis();
    GatewayRecord {
        gateway_id: GatewayId::from(gateway),
        booted_at: now - millis(2 * HOUR),
        heartbeat_at: now - millis(GATEWAY_DEAD_AFTER + MINUTE),
    }
}

fn row_of(gateway: &str) -> StoredConnectionEntity {
    StoredConnectionEntity {
        created_at: unix_millis() - millis(30 * MINUTE),
        ..row(Some(gateway), Duration::ZERO)
    }
}

fn orphaned(manager: &ConnectionManager, entry: &StoredConnectionEntity) -> bool {
    !manager.partition_orphaned(vec![entry]).0.is_empty()
}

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
    forwarder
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

    register(&registry, &GatewayId::from("self"), &manager)
        .await
        .unwrap();

    assert!(
        registry
            .records
            .lock()
            .unwrap()
            .contains_key(&GatewayId::from("self"))
    );
    assert!(orphaned(&manager, &dead_row));
    assert!(!orphaned(&manager, &row_of("self")));
}

#[tokio::test(start_paused = true)]
async fn a_round_forgets_gateways_dead_past_the_forget_threshold_and_keeps_the_rest() {
    let now = unix_millis();
    let long_dead = GatewayRecord {
        gateway_id: GatewayId::from("long-dead"),
        booted_at: now - millis(3 * GATEWAY_FORGET_AFTER),
        heartbeat_at: now - millis(GATEWAY_FORGET_AFTER + MINUTE),
    };
    let registry = FakeRegistry::holding(vec![long_dead, recently_dead("dead")]);
    let manager = ConnectionManager::new(UnusedRepo);
    let mut last_heartbeat = Instant::now();

    heartbeat_round(
        &registry,
        &GatewayId::from("self"),
        &manager,
        &mut last_heartbeat,
    )
    .await;

    assert_eq!(
        *registry.forgotten.lock().unwrap(),
        vec![GatewayId::from("long-dead")]
    );
    assert!(orphaned(&manager, &row_of("dead")));
    assert!(
        orphaned(&manager, &row_of("long-dead")),
        "a forgotten gateway's old rows stay orphaned"
    );
}

#[tokio::test(start_paused = true)]
async fn a_failed_round_keeps_the_last_snapshot_and_drops_nothing() {
    let registry = FakeRegistry::holding(vec![recently_dead("dead")]);
    let manager = ConnectionManager::new(UnusedRepo);
    let gateway = GatewayId::from("self");
    register(&registry, &gateway, &manager).await.unwrap();
    let held = hold_connection(&manager, "held");
    let mut last_heartbeat = Instant::now();

    registry.fail(true);
    tokio::time::advance(GATEWAY_HEARTBEAT_INTERVAL).await;
    heartbeat_round(&registry, &gateway, &manager, &mut last_heartbeat).await;

    assert!(orphaned(&manager, &row_of("dead")));
    assert!(
        manager.has_connection("held"),
        "a failed heartbeat alone drops nothing"
    );
    held.abort();
}

#[tokio::test(start_paused = true)]
async fn a_gateway_back_from_a_long_lapse_drops_its_connections() {
    let registry = FakeRegistry::default();
    let manager = ConnectionManager::new(UnusedRepo);
    let gateway = GatewayId::from("self");
    let held = hold_connection(&manager, "held");
    let mut last_heartbeat = Instant::now();

    tokio::time::advance(GATEWAY_EVICT_SELF_AFTER - SECOND).await;
    heartbeat_round(&registry, &gateway, &manager, &mut last_heartbeat).await;
    assert!(
        manager.has_connection("held"),
        "a short lapse cannot have been taken for a death"
    );

    registry.fail(true);
    tokio::time::advance(GATEWAY_EVICT_SELF_AFTER).await;
    heartbeat_round(&registry, &gateway, &manager, &mut last_heartbeat).await;
    assert!(manager.has_connection("held"), "still unrecorded");

    registry.fail(false);
    heartbeat_round(&registry, &gateway, &manager, &mut last_heartbeat).await;
    assert!(!manager.has_connection("held"));
    assert!(held.await.unwrap_err().is_cancelled());
}

#[tokio::test(start_paused = true)]
async fn the_heartbeat_runs_every_interval_until_shutdown() {
    let registry = Arc::new(FakeRegistry::default());
    let (heartbeats, mut heard) = mpsc::unbounded_channel();
    *registry.heartbeats.lock().unwrap() = Some(heartbeats);
    let shutdown = CancellationToken::new();
    let started = Instant::now();

    let heartbeat = tokio::spawn(run_heartbeat(
        registry.clone(),
        GatewayId::from("self"),
        ConnectionManager::new(UnusedRepo),
        shutdown.clone(),
    ));

    heard.recv().await.unwrap();
    heard.recv().await.unwrap();
    assert_eq!(started.elapsed(), 2 * GATEWAY_HEARTBEAT_INTERVAL);

    shutdown.cancel();
    heartbeat.await.unwrap();
}
