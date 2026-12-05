//! Which gateway instances are alive, so a send can tell a connection row
//! whose socket another instance holds from one an instance left behind when
//! it died.
//!
//! An instance removes its rows when a socket closes, but an instance that is
//! stopped (every deploy, every replaced task) or crashes removes nothing.
//! Its rows used to stay forever, and every send to their entity published
//! the message to the relay once per row, for no one to receive.

use crate::{
    constants::{
        GATEWAY_CLOCK_SKEW_MARGIN, GATEWAY_DEAD_AFTER, GATEWAY_EVICT_SELF_AFTER,
        GATEWAY_FORGET_AFTER, GATEWAY_HEARTBEAT_INTERVAL, GATEWAY_SNAPSHOT_MAX_AGE,
        UNREGISTERED_ROW_GRACE,
    },
    model::connection::StoredConnectionEntity,
    service::connection::ConnectionManager,
};
use anyhow::Result;
use async_trait::async_trait;
use connection_gateway_models::fanout::GatewayId;
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::time::{Instant, MissedTickBehavior};
use tokio_util::sync::CancellationToken;

#[cfg(test)]
mod test;

/// One gateway instance as the registry last heard from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayRecord {
    pub gateway_id: GatewayId,
    /// Unix milliseconds of the instance's first heartbeat.
    pub booted_at: u64,
    /// Unix milliseconds of the instance's latest heartbeat, by its clock.
    pub heartbeat_at: u64,
}

/// Where gateway instances record that they are alive. Object safe, so it is
/// an `#[async_trait]` held as `Arc<dyn GatewayRegistry>`.
#[async_trait]
pub trait GatewayRegistry: Send + Sync {
    /// Records that `gateway` is alive at `at` (unix milliseconds), keeping
    /// the boot time of its first heartbeat.
    async fn record_heartbeat(&self, gateway: &GatewayId, at: u64) -> Result<()>;

    /// Every instance the registry holds, alive or not.
    async fn gateways(&self) -> Result<Vec<GatewayRecord>>;

    /// Deletes `record`, unless its instance has sent a heartbeat since.
    async fn forget(&self, record: &GatewayRecord) -> Result<()>;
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

    /// What this snapshot says about rows at `now` (unix milliseconds).
    pub fn liveness_at(&self, now: u64) -> Liveness<'_> {
        let fresh = now.saturating_sub(self.taken_at) <= millis(GATEWAY_SNAPSHOT_MAX_AGE);
        let unregistered_rows_orphaned = self
            .gateways
            .values()
            .filter(|record| is_alive(record, now))
            .any(|record| now.saturating_sub(record.booted_at) >= millis(UNREGISTERED_ROW_GRACE));
        Liveness {
            snapshot: self,
            now,
            fresh,
            unregistered_rows_orphaned,
        }
    }
}

fn is_alive(record: &GatewayRecord, now: u64) -> bool {
    now.saturating_sub(record.heartbeat_at) < millis(GATEWAY_DEAD_AFTER)
}

/// Judges rows against a [RegistrySnapshot].
pub struct Liveness<'s> {
    snapshot: &'s RegistrySnapshot,
    now: u64,
    fresh: bool,
    unregistered_rows_orphaned: bool,
}

impl Liveness<'_> {
    /// Whether `entry` was left behind by an instance that is gone, so no
    /// socket answers to it.
    ///
    /// Only ever true on evidence of a death: anything the snapshot cannot
    /// speak for is treated as live and relayed, as every row was before.
    pub fn is_orphaned(&self, entry: &StoredConnectionEntity) -> bool {
        if !self.fresh {
            return false;
        }
        match &entry.gateway_id {
            Some(gateway) => match self.snapshot.gateways.get(gateway) {
                Some(record) => !is_alive(record, self.now),
                // An instance registers before it writes any row, so one
                // missing from a snapshot read after its row was written was
                // forgotten, long dead. A row newer than the snapshot may
                // belong to an instance that booted since.
                None => {
                    entry
                        .created_at
                        .saturating_add(millis(GATEWAY_CLOCK_SKEW_MARGIN))
                        < self.snapshot.taken_at
                }
            },
            None => self.unregistered_rows_orphaned,
        }
    }
}

/// Unix milliseconds now.
pub fn unix_millis() -> u64 {
    u64::try_from(chrono::Utc::now().timestamp_millis()).unwrap_or(0)
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// Registers `gateway` and reads the registry once. Run before serving: an
/// instance must be in the registry before it writes a row naming it.
pub fn register<'a>(
    registry: &'a dyn GatewayRegistry,
    gateway: &'a GatewayId,
    connections: &'a ConnectionManager,
) -> impl Future<Output = Result<()>> + Send + 'a {
    register_inner(registry, gateway, connections)
}

async fn register_inner(
    registry: &dyn GatewayRegistry,
    gateway: &GatewayId,
    connections: &ConnectionManager,
) -> Result<()> {
    let now = unix_millis();
    registry.record_heartbeat(gateway, now).await?;
    let records = registry.gateways().await?;
    connections.publish_registry_snapshot(RegistrySnapshot::new(now, records));
    Ok(())
}

/// Keeps `gateway` alive in the registry and the registry snapshot current,
/// until `shutdown`. Spawn it on a `TaskTracker` after [register].
pub fn run_heartbeat(
    registry: Arc<dyn GatewayRegistry>,
    gateway: GatewayId,
    connections: ConnectionManager,
    shutdown: CancellationToken,
) -> impl Future<Output = ()> + Send {
    run_heartbeat_inner(registry, gateway, connections, shutdown)
}

async fn run_heartbeat_inner(
    registry: Arc<dyn GatewayRegistry>,
    gateway: GatewayId,
    connections: ConnectionManager,
    shutdown: CancellationToken,
) {
    let mut tick = tokio::time::interval_at(
        Instant::now() + GATEWAY_HEARTBEAT_INTERVAL,
        GATEWAY_HEARTBEAT_INTERVAL,
    );
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut last_heartbeat = Instant::now();

    loop {
        tokio::select! {
            () = shutdown.cancelled() => break,
            _ = tick.tick() => {}
        }
        heartbeat_round(&*registry, &gateway, &connections, &mut last_heartbeat).await;
    }
}

/// One heartbeat: record this instance, read the registry, and forget
/// instances long dead. `last_heartbeat` is when this instance last recorded
/// one.
#[tracing::instrument(
    name = "connection_gateway.gateway_heartbeat",
    skip_all,
    fields(
        gateway_id = %gateway,
        heartbeat_recorded = tracing::field::Empty,
        live_gateway_count = tracing::field::Empty,
        forgotten_gateway_count = tracing::field::Empty,
        dropped_connection_count = tracing::field::Empty,
    )
)]
pub(crate) async fn heartbeat_round(
    registry: &dyn GatewayRegistry,
    gateway: &GatewayId,
    connections: &ConnectionManager,
    last_heartbeat: &mut Instant,
) {
    let span = tracing::Span::current();
    let now = unix_millis();

    let recorded = registry
        .record_heartbeat(gateway, now)
        .await
        .inspect_err(|error| {
            tracing::warn!(error = ?error, "failed to record gateway heartbeat");
        })
        .is_ok();
    span.record("heartbeat_recorded", recorded);
    if recorded {
        let lapse = last_heartbeat.elapsed();
        *last_heartbeat = Instant::now();
        // Others may have taken this instance for dead and deleted its rows,
        // so its sockets would hear nothing sent from elsewhere. Their
        // clients reconnect and write fresh rows.
        if lapse >= GATEWAY_EVICT_SELF_AFTER {
            let dropped = connections.drop_all_connections().await;
            span.record("dropped_connection_count", dropped);
            tracing::warn!(
                lapse_ms = millis(lapse),
                dropped,
                "gateway heartbeat lapsed long enough to be taken for dead; dropped its connections"
            );
        }
    }

    let records = match registry.gateways().await {
        Ok(records) => records,
        Err(error) => {
            tracing::warn!(error = ?error, "failed to read the gateway registry");
            return;
        }
    };
    let (forgettable, kept): (Vec<_>, Vec<_>) = records.into_iter().partition(|record| {
        now.saturating_sub(record.heartbeat_at) >= millis(GATEWAY_FORGET_AFTER)
    });
    span.record(
        "live_gateway_count",
        kept.iter().filter(|record| is_alive(record, now)).count(),
    );
    connections.publish_registry_snapshot(RegistrySnapshot::new(now, kept));

    let mut forgotten = 0_usize;
    for record in &forgettable {
        registry
            .forget(record)
            .await
            .inspect(|()| forgotten += 1)
            .inspect_err(|error| {
                tracing::warn!(
                    error = ?error,
                    forgotten_gateway_id = %record.gateway_id,
                    "failed to forget a dead gateway"
                );
            })
            .ok();
    }
    span.record("forgotten_gateway_count", forgotten);
}
