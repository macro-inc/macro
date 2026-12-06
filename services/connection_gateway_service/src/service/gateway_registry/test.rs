use super::*;
use crate::{
    model::{connection::Connection, tracking::EntityConnectionExt},
    service::connection::{
        AddConnectionError,
        fake::{CleanupRepo, UnusedRepo},
    },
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

mod heartbeat;
mod lease;
mod observer;
mod snapshot;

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
    matches!(added, Err(AddConnectionError::LeaseExpired))
        && !manager.has_connection("new-connection")
        && manager.connection_count.load(Ordering::SeqCst) == held
        && !inserted(repo).contains(&"new-connection".to_owned())
        && cancelled
}

/// The connection ids `repo` has written a new socket's row for.
fn inserted(repo: &CleanupRepo) -> Vec<String> {
    repo.connections_inserted.lock().unwrap().clone()
}

impl ConnectionManager {
    fn liveness_is_fresh(&self) -> bool {
        self.partition_orphaned(Vec::new()).snapshot_fresh
    }
}
