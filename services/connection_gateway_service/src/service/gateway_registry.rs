//! Which gateway instances are alive, so a send can tell a connection row
//! whose socket another instance holds from one an instance left behind when
//! it died.
//!
//! An instance removes its rows when a socket closes, but an instance that is
//! stopped (every deploy, every replaced task) or crashes removes nothing.
//! Its rows used to stay forever, and every send to their entity published
//! the message to the relay once per row, for no one to receive.
//!
//! The verdict only ever says orphaned on evidence of a death, judged at the
//! moment the registry was read, and only for rows written well before that
//! read. An instance whose own heartbeat lapses drops its sockets and refuses
//! new ones before others can take it for dead, so no live socket is behind a
//! row judged orphaned.

use crate::{
    constants::{
        BACKGROUND_CALL_TIMEOUT, FORGOTTEN_GATEWAY_ROW_MIN_AGE, GATEWAY_CLOCK_SKEW_MARGIN,
        GATEWAY_DEAD_AFTER, GATEWAY_EVICT_SELF_AFTER, GATEWAY_FORGET_AFTER,
        GATEWAY_FORGET_LIMIT_PER_ROUND, GATEWAY_HEARTBEAT_INTERVAL, GATEWAY_SNAPSHOT_MAX_AGE,
        UNREGISTERED_ROW_GRACE,
    },
    model::connection::StoredConnectionEntity,
    service::connection::ConnectionManager,
};
use anyhow::Result;
use async_trait::async_trait;
use connection_gateway_models::fanout::GatewayId;
use futures::future::join_all;
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::time::{Instant, MissedTickBehavior};
use tokio_util::sync::CancellationToken;
use tracing::Instrument;

#[cfg(test)]
mod test;

/// One gateway instance as the registry last heard from it. A time the item
/// does not hold readably is `None`, and nothing is concluded from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayRecord {
    pub gateway_id: GatewayId,
    /// Unix milliseconds the instance booted, by its clock.
    pub booted_at: Option<u64>,
    /// Unix milliseconds of the instance's latest heartbeat, by its clock.
    pub heartbeat_at: Option<u64>,
}

/// Where gateway instances record that they are alive. Object safe, so it is
/// an `#[async_trait]` held as `Arc<dyn GatewayRegistry>`.
#[async_trait]
pub trait GatewayRegistry: Send + Sync {
    /// Records that `gateway`, booted at `booted_at`, is alive at `at` (unix
    /// milliseconds).
    async fn record_heartbeat(&self, gateway: &GatewayId, booted_at: u64, at: u64) -> Result<()>;

    /// Every instance the registry holds, alive or not.
    async fn gateways(&self) -> Result<Vec<GatewayRecord>>;

    /// Deletes `gateway`'s entry, unless it has recorded a heartbeat since
    /// `heartbeat_at`.
    async fn forget(&self, gateway: &GatewayId, heartbeat_at: u64) -> Result<()>;
}

/// The registry as read at one moment.
#[derive(Debug, Clone, Default)]
pub struct RegistrySnapshot {
    /// Unix milliseconds, taken before the read. Zero before the first read,
    /// which makes the snapshot too old to judge anything.
    pub taken_at: u64,
    pub gateways: HashMap<GatewayId, GatewayRecord>,
}

impl RegistrySnapshot {
    pub fn new(taken_at: u64, records: Vec<GatewayRecord>) -> Self {
        Self {
            taken_at,
            gateways: records
                .into_iter()
                .map(|record| (record.gateway_id.clone(), record))
                .collect(),
        }
    }

    /// How long before this snapshot was read `record`'s instance last
    /// recorded a heartbeat, if its entry says.
    fn silent_for(&self, record: &GatewayRecord) -> Option<u64> {
        Some(self.taken_at.saturating_sub(record.heartbeat_at?))
    }

    /// Whether `record`'s instance was dead when this snapshot was read. An
    /// entry without a readable heartbeat is neither dead nor alive.
    fn was_dead(&self, record: &GatewayRecord) -> bool {
        self.silent_for(record)
            .is_some_and(|silent| silent >= millis(GATEWAY_DEAD_AFTER))
    }

    /// The instances known alive when this snapshot was read.
    fn live_gateways(&self) -> impl Iterator<Item = &GatewayRecord> {
        self.gateways.values().filter(|record| {
            self.silent_for(record)
                .is_some_and(|silent| silent < millis(GATEWAY_DEAD_AFTER))
        })
    }

    /// The boot time of the oldest live instance, if the snapshot says when
    /// every live instance booted and that one has been up for
    /// [UNREGISTERED_ROW_GRACE]. A row without a gateway written before it
    /// was written before any instance now alive booted.
    fn settled_since(&self) -> Option<u64> {
        let mut oldest: Option<u64> = None;
        for record in self.live_gateways() {
            let booted_at = record.booted_at?;
            oldest = Some(oldest.map_or(booted_at, |oldest| oldest.min(booted_at)));
        }
        oldest.filter(|booted_at| {
            self.taken_at.saturating_sub(*booted_at) >= millis(UNREGISTERED_ROW_GRACE)
        })
    }

    /// What this snapshot says about rows at `now` (unix milliseconds).
    pub fn liveness_at(&self, now: u64) -> Liveness<'_> {
        Liveness {
            snapshot: self,
            fresh: now.saturating_sub(self.taken_at) <= millis(GATEWAY_SNAPSHOT_MAX_AGE),
            settled_since: self.settled_since(),
        }
    }
}

/// Judges rows against a [RegistrySnapshot].
pub struct Liveness<'s> {
    snapshot: &'s RegistrySnapshot,
    fresh: bool,
    settled_since: Option<u64>,
}

impl Liveness<'_> {
    /// Whether the snapshot is recent enough to judge rows by.
    pub fn is_fresh(&self) -> bool {
        self.fresh
    }

    /// Whether `entry` was left behind by an instance that is gone, so no
    /// socket answers to it.
    ///
    /// Only ever true on evidence of a death: anything the snapshot cannot
    /// speak for is treated as live and relayed, as every row was before.
    pub fn is_orphaned(&self, entry: &StoredConnectionEntity) -> bool {
        if !self.fresh {
            return false;
        }
        let snapshot = self.snapshot;
        let written_before = |at: u64| {
            entry
                .created_at
                .saturating_add(millis(GATEWAY_CLOCK_SKEW_MARGIN))
                < at
        };
        match &entry.gateway_id {
            Some(gateway) => match snapshot.gateways.get(gateway) {
                // A row written after the read may be from a socket the
                // instance opened once it was back from a lapse.
                Some(record) => snapshot.was_dead(record) && written_before(snapshot.taken_at),
                // An instance registers before it writes a row naming it and
                // is forgotten only long after it died, so a missing one
                // with a row this old was forgotten. A younger row may be
                // from an instance that registered after the read.
                None => written_before(
                    snapshot
                        .taken_at
                        .saturating_sub(millis(FORGOTTEN_GATEWAY_ROW_MIN_AGE)),
                ),
            },
            // From before instances registered, or from an instance rolled
            // back to before that: orphaned only if older than every live
            // registered instance, once those have been up long enough to
            // have replaced every instance that wrote such rows.
            None => self.settled_since.is_some_and(written_before),
        }
    }
}

/// Unix milliseconds now.
pub fn unix_millis() -> u64 {
    u64::try_from(chrono::Utc::now().timestamp_millis()).unwrap_or(0)
}

pub(crate) fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// `call`, failed if it takes longer than [BACKGROUND_CALL_TIMEOUT].
pub(crate) async fn bounded<T>(call: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(BACKGROUND_CALL_TIMEOUT, call)
        .await
        .map_err(|_| anyhow::anyhow!("timed out after {BACKGROUND_CALL_TIMEOUT:?}"))?
}

/// This instance's place in the registry, held by its heartbeat loop.
#[derive(Debug)]
pub struct Registration {
    gateway: GatewayId,
    /// Unix milliseconds this instance booted, written with every heartbeat.
    booted_at: u64,
    /// When this instance started the latest heartbeat that was recorded.
    renewed: Instant,
}

/// Registers `gateway` and reads the registry once. Run before serving: an
/// instance must be in the registry before it writes a row naming it, so a
/// failed heartbeat fails startup. A failed read does not: sends judge
/// nothing until the first heartbeat round reads it.
pub fn register<'a>(
    registry: &'a dyn GatewayRegistry,
    gateway: GatewayId,
    connections: &'a ConnectionManager,
) -> impl Future<Output = Result<Registration>> + Send + 'a {
    register_inner(registry, gateway, connections)
}

async fn register_inner(
    registry: &dyn GatewayRegistry,
    gateway: GatewayId,
    connections: &ConnectionManager,
) -> Result<Registration> {
    let renewed = Instant::now();
    let booted_at = unix_millis();
    bounded(registry.record_heartbeat(&gateway, booted_at, booted_at)).await?;
    read_registry(registry, connections)
        .await
        .inspect_err(|error| {
            tracing::warn!(error = ?error, "failed to read the gateway registry at startup");
        })
        .ok();
    Ok(Registration {
        gateway,
        booted_at,
        renewed,
    })
}

/// Keeps this instance alive in the registry and the registry snapshot
/// current, until `shutdown`. Spawn it on a `TaskTracker` after [register].
pub fn run_heartbeat(
    registry: Arc<dyn GatewayRegistry>,
    registration: Registration,
    connections: ConnectionManager,
    shutdown: CancellationToken,
) -> impl Future<Output = ()> + Send {
    run_heartbeat_inner(registry, registration, connections, shutdown)
}

async fn run_heartbeat_inner(
    registry: Arc<dyn GatewayRegistry>,
    mut registration: Registration,
    connections: ConnectionManager,
    shutdown: CancellationToken,
) {
    let mut tick = tokio::time::interval_at(
        Instant::now() + GATEWAY_HEARTBEAT_INTERVAL,
        GATEWAY_HEARTBEAT_INTERVAL,
    );
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            () = shutdown.cancelled() => break,
            _ = tick.tick() => {}
        }
        heartbeat_round(&*registry, &mut registration, &connections).await;
    }
}

/// One heartbeat: record this instance, drop its sockets if its heartbeat
/// has lapsed long enough for others to judge it dead soon, read the
/// registry, and forget instances long dead. Every call is bounded, so a
/// round ends within a few [BACKGROUND_CALL_TIMEOUT]s.
#[tracing::instrument(
    name = "connection_gateway.gateway_heartbeat",
    skip_all,
    fields(gateway_id = %registration.gateway)
)]
pub(crate) async fn heartbeat_round(
    registry: &dyn GatewayRegistry,
    registration: &mut Registration,
    connections: &ConnectionManager,
) {
    renew(registry, registration, connections).await;
    let Some(snapshot) = read_registry(registry, connections)
        .await
        .inspect_err(|error| {
            tracing::warn!(error = ?error, "failed to read the gateway registry");
        })
        .ok()
    else {
        return;
    };
    forget_long_dead(registry, &snapshot).await;
}

/// Records a heartbeat, and drops this instance's sockets when its last
/// recorded one is [GATEWAY_EVICT_SELF_AFTER] old.
///
/// After a failure, others may soon take this instance for dead and delete
/// its rows, so it drops its sockets and refuses new ones until a heartbeat
/// is recorded again: no socket is left that the rest of the fleet cannot
/// reach. After a success that ends such a lapse, it drops whatever it holds
/// once more (an upgrade under way when it started refusing, or every socket
/// if the instance was paused and never ran the failing rounds) before it
/// accepts again. The dropped clients reconnect and write fresh rows.
async fn renew(
    registry: &dyn GatewayRegistry,
    registration: &mut Registration,
    connections: &ConnectionManager,
) {
    let span = tracing::info_span!(
        "connection_gateway.gateway_heartbeat.renew",
        recorded = tracing::field::Empty,
        lapse_ms = tracing::field::Empty,
    );
    let started = Instant::now();
    let at = unix_millis();
    let recorded =
        bounded(registry.record_heartbeat(&registration.gateway, registration.booted_at, at))
            .instrument(span.clone())
            .await
            .inspect_err(|error| {
                tracing::warn!(parent: &span, error = ?error, "failed to record gateway heartbeat");
            })
            .is_ok();
    span.record("recorded", recorded);

    if recorded {
        let lapse = started.saturating_duration_since(registration.renewed);
        span.record("lapse_ms", millis(lapse));
        registration.renewed = started;
        if lapse >= GATEWAY_EVICT_SELF_AFTER {
            evict_self(connections, lapse, "recorded a heartbeat after a lapse").await;
        }
        connections.set_lapsed(false);
    } else {
        let lapse = registration.renewed.elapsed();
        span.record("lapse_ms", millis(lapse));
        if lapse >= GATEWAY_EVICT_SELF_AFTER {
            connections.set_lapsed(true);
            evict_self(connections, lapse, "heartbeat lapsed").await;
        }
    }
}

/// Drops every socket this instance holds, so their clients reconnect.
async fn evict_self(connections: &ConnectionManager, lapse: Duration, reason: &'static str) {
    let span = tracing::info_span!(
        "connection_gateway.gateway_heartbeat.evict_self",
        reason,
        lapse_ms = millis(lapse),
        dropped_connection_count = tracing::field::Empty,
        undeleted_connection_count = tracing::field::Empty,
    );
    let dropped = connections
        .drop_all_connections()
        .instrument(span.clone())
        .await;
    span.record("dropped_connection_count", dropped.dropped);
    span.record("undeleted_connection_count", dropped.undeleted);
    if dropped.dropped > 0 {
        tracing::warn!(
            parent: &span,
            reason,
            lapse_ms = millis(lapse),
            dropped = dropped.dropped,
            undeleted = dropped.undeleted,
            error = ?dropped.error,
            "gateway heartbeat lapsed long enough to be taken for dead; dropped its connections"
        );
    }
}

/// Reads the registry and hands the snapshot to sends.
async fn read_registry(
    registry: &dyn GatewayRegistry,
    connections: &ConnectionManager,
) -> Result<RegistrySnapshot> {
    let span = tracing::info_span!(
        "connection_gateway.gateway_heartbeat.read",
        gateway_count = tracing::field::Empty,
        live_gateway_count = tracing::field::Empty,
    );
    let taken_at = unix_millis();
    let records = bounded(registry.gateways())
        .instrument(span.clone())
        .await?;
    let snapshot = RegistrySnapshot::new(taken_at, records);
    span.record("gateway_count", snapshot.gateways.len());
    span.record("live_gateway_count", snapshot.live_gateways().count());
    connections.publish_registry_snapshot(snapshot.clone());
    Ok(snapshot)
}

/// Deletes up to [GATEWAY_FORGET_LIMIT_PER_ROUND] entries of instances dead
/// for [GATEWAY_FORGET_AFTER]. An entry without a readable heartbeat is
/// never forgotten.
async fn forget_long_dead(registry: &dyn GatewayRegistry, snapshot: &RegistrySnapshot) {
    let forgettable: Vec<(GatewayId, u64)> = snapshot
        .gateways
        .values()
        .filter(|record| {
            snapshot
                .silent_for(record)
                .is_some_and(|silent| silent >= millis(GATEWAY_FORGET_AFTER))
        })
        .filter_map(|record| Some((record.gateway_id.clone(), record.heartbeat_at?)))
        .take(GATEWAY_FORGET_LIMIT_PER_ROUND)
        .collect();
    if forgettable.is_empty() {
        return;
    }
    let span = tracing::info_span!(
        "connection_gateway.gateway_heartbeat.forget",
        forgettable_count = forgettable.len(),
        failed_count = tracing::field::Empty,
    );
    let attempted = forgettable.len();
    // At most [GATEWAY_FORGET_LIMIT_PER_ROUND], so all at once.
    let results: Vec<Result<()>> = bounded(async {
        Ok(join_all(
            forgettable
                .iter()
                .map(|(gateway, heartbeat_at)| registry.forget(gateway, *heartbeat_at)),
        )
        .await)
    })
    .instrument(span.clone())
    .await
    .unwrap_or_else(|timeout| vec![Err(timeout)]);

    let mut errors = results.into_iter().filter_map(Result::err);
    let Some(first_error) = errors.next() else {
        return;
    };
    let failed = 1 + errors.count();
    span.record("failed_count", failed);
    tracing::warn!(
        parent: &span,
        error = ?first_error,
        failed,
        attempted,
        "failed to forget dead gateways"
    );
}
