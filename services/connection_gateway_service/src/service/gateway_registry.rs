//! Which gateway instances are alive, so a send can tell a connection row
//! whose socket another instance holds from one an instance left behind when
//! it died.
//!
//! An instance removes its rows when a socket closes, but an instance that is
//! stopped (every deploy, every replaced task) or crashes removes nothing.
//! Its rows used to stay forever, and every send to their entity published
//! the message to the relay once per row, for no one to receive.
//!
//! No instance trusts another's wall clock to call it dead. Each watches the
//! registry across its own reads and calls an instance dead once it has gone
//! [GATEWAY_DEAD_AFTER] of its own monotonic time without seeing a new
//! heartbeat from it. An instance whose own heartbeat goes unrecorded for
//! half that long exits, so it holds no socket by then, and its replacement
//! boots under a new id. So does one whose heartbeat finds its entry deleted:
//! peers may take an instance missing from the registry for dead, and its
//! heartbeat does not write the entry back.

use crate::{
    constants::{
        BACKGROUND_CALL_TIMEOUT, GATEWAY_CLOCK_SKEW_MARGIN, GATEWAY_DEAD_AFTER,
        GATEWAY_EVICT_SELF_AFTER, GATEWAY_FORGET_AFTER, GATEWAY_FORGET_LIMIT_PER_ROUND,
        GATEWAY_HEARD_OF_CAPACITY, GATEWAY_HEARTBEAT_INTERVAL, GATEWAY_OBSERVED_CAPACITY,
        GATEWAY_READ_GAP_LIMIT, GATEWAY_SNAPSHOT_MAX_AGE,
    },
    model::{connection::StoredConnectionEntity, message::record_span_error},
    service::connection::ConnectionManager,
};
use anyhow::Result;
use async_trait::async_trait;
use connection_gateway_models::fanout::GatewayId;
use futures::future::join_all;
use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    ops::ControlFlow,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::Duration,
};
use tokio::time::{Instant, MissedTickBehavior};
use tokio_util::sync::{CancellationToken, WaitForCancellationFutureOwned};
use tracing::Instrument;

#[cfg(test)]
mod test;

/// One gateway instance as the registry last heard from it. A time the item
/// does not hold readably is `None`, and nothing is concluded from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayRecord {
    pub gateway_id: GatewayId,
    /// Unix milliseconds the instance booted, by its clock: for whoever
    /// reads the table, not for any verdict.
    pub booted_at: Option<u64>,
    /// Unix milliseconds of the instance's latest heartbeat, by its clock.
    /// Each heartbeat writes a later one than the last.
    pub heartbeat_at: Option<u64>,
}

/// Where gateway instances record that they are alive. Object safe, so it is
/// an `#[async_trait]` held as `Arc<dyn GatewayRegistry>`.
#[async_trait]
pub trait GatewayRegistry: Send + Sync {
    /// Creates the entry of `gateway`, booted at `booted_at` (unix
    /// milliseconds), with that as its first heartbeat.
    async fn register(&self, gateway: &GatewayId, booted_at: u64) -> Result<()>;

    /// Records that `gateway`, booted at `booted_at`, is alive at `at` (unix
    /// milliseconds), unless its entry is gone: it is never created again.
    async fn record_heartbeat(
        &self,
        gateway: &GatewayId,
        booted_at: u64,
        at: u64,
    ) -> Result<Recorded>;

    /// Every instance the registry holds, alive or not, as of a read that
    /// sees every write acknowledged before it began.
    async fn gateways(&self) -> Result<Vec<GatewayRecord>>;

    /// Deletes `gateway`'s entry, unless it has recorded a heartbeat since
    /// `heartbeat_at`.
    async fn forget(&self, gateway: &GatewayId, heartbeat_at: u64) -> Result<()>;
}

/// What became of a heartbeat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded {
    /// The instance's entry holds it.
    Held,
    /// The instance's entry was gone, deleted since its last heartbeat, and
    /// nothing was written.
    EntryDeleted,
}

/// The registry as read at one moment, with this instance's verdicts.
#[derive(Debug, Clone, Default)]
pub struct RegistrySnapshot {
    /// When the read started, by this instance's monotonic clock. `None`
    /// before the first read, which makes the snapshot too old to judge by.
    read_at: Option<Instant>,
    /// Unix milliseconds the read started, by this instance's clock.
    taken_at: u64,
    gateways: HashMap<GatewayId, GatewayRecord>,
    /// Instances this instance had seen no new heartbeat from for
    /// [GATEWAY_DEAD_AFTER] when the read started, whether the registry
    /// still holds them or not.
    dead: HashSet<GatewayId>,
}

impl RegistrySnapshot {
    pub(crate) fn new(
        read_at: Instant,
        taken_at: u64,
        records: Vec<GatewayRecord>,
        dead: HashSet<GatewayId>,
    ) -> Self {
        let gateways = records
            .into_iter()
            .map(|record| (record.gateway_id.clone(), record))
            .collect();
        Self {
            read_at: Some(read_at),
            taken_at,
            gateways,
            dead,
        }
    }

    /// What this snapshot says about rows now.
    pub fn liveness(&self) -> Liveness<'_> {
        Liveness {
            snapshot: self,
            fresh: self
                .read_at
                .is_some_and(|read_at| read_at.elapsed() <= GATEWAY_SNAPSHOT_MAX_AGE),
        }
    }

    /// The instance `entry` names, if this snapshot neither holds it nor
    /// judged it dead: one that registered after the read, or one forgotten
    /// before this instance saw it die.
    pub(crate) fn unknown_gateway<'e>(
        &self,
        entry: &'e StoredConnectionEntity,
    ) -> Option<&'e GatewayId> {
        entry.gateway_id.as_ref().filter(|gateway| {
            !self.gateways.contains_key(*gateway) && !self.dead.contains(*gateway)
        })
    }

    /// Up to [GATEWAY_FORGET_LIMIT_PER_ROUND] entries to delete, with the
    /// heartbeat each must still hold: of instances judged dead whose last
    /// heartbeat was [GATEWAY_FORGET_AFTER] old when the registry was read.
    fn forgettable(&self) -> Vec<(GatewayId, u64)> {
        self.gateways
            .values()
            .filter(|record| self.dead.contains(&record.gateway_id))
            .filter_map(|record| {
                let heartbeat_at = record.heartbeat_at?;
                (self.taken_at.saturating_sub(heartbeat_at) >= millis(GATEWAY_FORGET_AFTER))
                    .then(|| (record.gateway_id.clone(), heartbeat_at))
            })
            .take(GATEWAY_FORGET_LIMIT_PER_ROUND)
            .collect()
    }
}

/// Judges rows against a [RegistrySnapshot].
pub struct Liveness<'s> {
    snapshot: &'s RegistrySnapshot,
    fresh: bool,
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
        // A row naming no instance is from before instances registered, or
        // from one rolled back to before that. Nothing says whether the
        // instance that wrote it still runs, so it is never judged.
        let Some(gateway) = &entry.gateway_id else {
            return false;
        };
        // A dead instance writes nothing, so a row written or pinged around
        // the read is never judged by it.
        let last_written = entry.created_at.max(entry.last_ping.unwrap_or(0));
        self.snapshot.dead.contains(gateway)
            && last_written.saturating_add(millis(GATEWAY_CLOCK_SKEW_MARGIN))
                < self.snapshot.taken_at
    }
}

/// What this instance has seen of each gateway instance across its registry
/// reads. It calls one dead once it has gone [GATEWAY_DEAD_AFTER] of its own
/// monotonic time without seeing a new heartbeat from it, so no instance's
/// wall clock, its own included, can make a live one read as dead.
///
/// A missing entry is weaker evidence: it takes with it any heartbeat written
/// since the read before. Absence counts only across reads at most
/// [GATEWAY_READ_GAP_LIMIT] apart with none failing between them, so the
/// count starts again from the read that finds an entry missing, and from
/// the first read after a gap or a failed read, unless the instance is dead
/// already. An instance stays dead until a new heartbeat, until its entry
/// reads as unreadable, or until its observation ends: after a day missing,
/// or earlier when its place goes to another at the bound. A row that still
/// names it is heard of afresh then, and relayed until it is judged again.
///
/// It watches at most [GATEWAY_OBSERVED_CAPACITY] instances. At the bound,
/// an instance the registry holds takes the place of one judged dead and
/// gone from the registry, the longest gone first, so forgetting dead
/// entries makes room.
#[derive(Debug, Default)]
pub(crate) struct RegistryObserver {
    seen: HashMap<GatewayId, Observation>,
    /// Instances rows name that the registry did not hold, to watch from the
    /// next read on.
    heard_of: HashSet<GatewayId>,
    /// When the latest read ended: `None` before the first, and once a read
    /// fails.
    last_read_ended: Option<Instant>,
}

#[derive(Debug)]
struct Observation {
    /// The newest heartbeat seen from it, if any.
    heartbeat: Option<u64>,
    /// When this instance began waiting for a heartbeat newer than
    /// `heartbeat`: the end of the read that first showed it or, for an
    /// instance missing before it was judged dead, of the first read of an
    /// unbroken run that found it missing.
    since: Instant,
    /// What the latest read held for it.
    entry: Held,
    /// Judged dead by the latest read. Once it is, absence restarts no
    /// count: it stays dead until a new heartbeat, until its entry reads as
    /// unreadable, or until its observation ends.
    dead: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    /// An entry with a readable heartbeat.
    Readable,
    /// An entry whose heartbeat could not be read: never judged dead.
    Unreadable,
    /// No entry, since the read that ended then. A serving instance never
    /// writes a deleted entry back: it exits ([Recorded::EntryDeleted]).
    Missing(Instant),
}

impl RegistryObserver {
    /// Notes instances that rows name but the registry did not hold. Call it
    /// before a read starts: only reads that started after an instance was
    /// heard of count as finding it missing.
    /// At most [GATEWAY_HEARD_OF_CAPACITY] a read, and none once it watches
    /// [GATEWAY_OBSERVED_CAPACITY]: an instance it does not watch is never
    /// judged, and its rows are relayed to.
    pub(crate) fn hear(&mut self, gateways: impl IntoIterator<Item = GatewayId>) {
        for gateway in gateways {
            if self.heard_of.len() >= GATEWAY_HEARD_OF_CAPACITY
                || self.seen.len() + self.heard_of.len() >= GATEWAY_OBSERVED_CAPACITY
            {
                break;
            }
            if !self.seen.contains_key(&gateway) {
                self.heard_of.insert(gateway);
            }
        }
    }

    /// Notes a read that failed: absence seen before it and after it is not
    /// one run, however soon the next read starts.
    pub(crate) fn read_failed(&mut self) {
        self.last_read_ended = None;
    }

    /// Takes in a read that started at `read_at` (unix milliseconds
    /// `taken_at`) and ended at `read_ended`, and returns the snapshot.
    pub(crate) fn observe(
        &mut self,
        read_at: Instant,
        read_ended: Instant,
        taken_at: u64,
        records: Vec<GatewayRecord>,
    ) -> RegistrySnapshot {
        let held: HashSet<&GatewayId> = records.iter().map(|record| &record.gateway_id).collect();
        // An entry deleted and written back between two reads leaves no
        // trace, so absence seen across a gap says nothing about the gap.
        let unbroken = self.last_read_ended.is_some_and(|ended| {
            read_at.saturating_duration_since(ended) <= GATEWAY_READ_GAP_LIMIT
        });
        self.last_read_ended = Some(read_ended);
        self.make_room(&records, &held, read_ended);
        for record in &records {
            let room = self.seen.len() < GATEWAY_OBSERVED_CAPACITY;
            let entry = match record.heartbeat_at {
                Some(_) => Held::Readable,
                None => Held::Unreadable,
            };
            match self.seen.entry(record.gateway_id.clone()) {
                Entry::Occupied(mut occupied) => {
                    let observation = occupied.get_mut();
                    if record.heartbeat_at.is_some() && record.heartbeat_at != observation.heartbeat
                    {
                        observation.heartbeat = record.heartbeat_at;
                        observation.since = read_ended;
                        observation.dead = false;
                    }
                    observation.entry = entry;
                }
                Entry::Vacant(vacant) if room => {
                    vacant.insert(Observation {
                        heartbeat: record.heartbeat_at,
                        since: read_ended,
                        entry,
                        dead: false,
                    });
                }
                Entry::Vacant(_) => {}
            }
        }
        for (gateway, observation) in &mut self.seen {
            if held.contains(gateway) {
                continue;
            }
            let newly_missing = !matches!(observation.entry, Held::Missing(_));
            if newly_missing {
                observation.entry = Held::Missing(read_ended);
            }
            // Any heartbeat written since the last read that held it is gone
            // with the entry, and one may have come and gone in a gap.
            if !observation.dead && (newly_missing || !unbroken) {
                observation.since = read_ended;
            }
        }
        for gateway in self.heard_of.drain() {
            if !held.contains(&gateway) && self.seen.len() < GATEWAY_OBSERVED_CAPACITY {
                self.seen.entry(gateway).or_insert(Observation {
                    heartbeat: None,
                    since: read_ended,
                    entry: Held::Missing(read_ended),
                    dead: false,
                });
            }
        }
        // Missing for a day: a row that still names it is heard of again.
        self.seen.retain(|_, observation| {
            !matches!(observation.entry, Held::Missing(missing_since)
                if read_at.saturating_duration_since(missing_since) >= GATEWAY_FORGET_AFTER)
        });

        for observation in self.seen.values_mut() {
            observation.dead = observation.entry != Held::Unreadable
                && read_at.saturating_duration_since(observation.since) >= GATEWAY_DEAD_AFTER;
        }
        let dead = self
            .seen
            .iter()
            .filter(|(_, observation)| observation.dead)
            .map(|(gateway, _)| gateway.clone())
            .collect();
        RegistrySnapshot::new(read_at, taken_at, records, dead)
    }

    /// Makes room, as far as the bound needs, for instances in `records` it
    /// does not watch yet, by no longer watching ones judged dead that the
    /// registry no longer holds, the longest gone first. A row that still
    /// names one is relayed to, and heard of again once there is room.
    fn make_room(
        &mut self,
        records: &[GatewayRecord],
        held: &HashSet<&GatewayId>,
        read_ended: Instant,
    ) {
        let arriving = records
            .iter()
            .filter(|record| !self.seen.contains_key(&record.gateway_id))
            .count();
        let excess = (self.seen.len() + arriving).saturating_sub(GATEWAY_OBSERVED_CAPACITY);
        if excess == 0 {
            return;
        }
        let mut gone: Vec<(Instant, GatewayId)> = self
            .seen
            .iter()
            .filter(|(gateway, observation)| observation.dead && !held.contains(gateway))
            .map(|(gateway, observation)| {
                let missing_since = match observation.entry {
                    Held::Missing(since) => since,
                    Held::Readable | Held::Unreadable => read_ended,
                };
                (missing_since, gateway.clone())
            })
            .collect();
        gone.sort_unstable_by_key(|(missing_since, _)| *missing_since);
        for (_, gateway) in gone.into_iter().take(excess) {
            self.seen.remove(&gateway);
        }
    }
}

/// A new boot-unique id for a gateway instance: a restarted instance is a
/// new gateway, and the rows the old one left read as orphaned once it stops
/// sending heartbeats.
pub fn new_gateway_id() -> GatewayId {
    GatewayId(uuid::Uuid::now_v7().to_string())
}

/// `id` as a gateway id, if it is a UUID of any version ([new_gateway_id]
/// mints v7 ones), spelled as stored so it matches the rows naming it. A
/// registry entry whose key is not one is never read, so a gateway it names
/// counts as missing.
pub(crate) fn parse_gateway_id(id: &str) -> Option<GatewayId> {
    uuid::Uuid::try_parse(id).ok()?;
    Some(GatewayId(id.to_owned()))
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

/// When a heartbeat started, by both clocks.
#[derive(Debug, Clone, Copy)]
struct Renewal {
    at: Instant,
    unix_millis: u64,
}

impl Renewal {
    fn now() -> Self {
        Self {
            at: Instant::now(),
            unix_millis: unix_millis(),
        }
    }

    /// The longer of the time since it by either clock: the monotonic clock
    /// stands still while the host is suspended, and the wall clock can be
    /// set back.
    fn elapsed(&self) -> Duration {
        self.at.elapsed().max(Duration::from_millis(
            unix_millis().saturating_sub(self.unix_millis),
        ))
    }
}

/// This instance's hold on the sockets it serves: it holds until a check
/// finds its latest recorded heartbeat started [GATEWAY_EVICT_SELF_AFTER]
/// ago, or a heartbeat finds its registry entry deleted, and never again
/// after that. Shared by the heartbeat, which renews it and exits once it
/// has expired, and the socket handlers, which take a socket only while it
/// holds.
#[derive(Debug, Default)]
pub struct Lease {
    /// The latest recorded heartbeat. `None` until the instance registers:
    /// a manager that never does holds no sockets of its own to judge.
    renewed: Mutex<Option<Renewal>>,
    /// How the lease expired, as the first check to find it expired saw it;
    /// unset while it holds. Kept so a wall clock set back, or a renewal
    /// racing the check, cannot make it hold again: whatever check saw it
    /// first, the instance exits.
    expired: OnceLock<Expired>,
    /// Cancelled once the lease has expired, for the instance to exit.
    lapsed: CancellationToken,
}

impl Lease {
    /// Whether this instance may take and keep sockets.
    pub fn holds(&self) -> bool {
        !self.lapsed.is_cancelled() && self.expired().is_none()
    }

    /// How the lease expired, if it has: as the first check that found it
    /// expired saw it, whether because the latest recorded heartbeat started
    /// [GATEWAY_EVICT_SELF_AFTER] ago or more, or because a heartbeat found
    /// the entry deleted.
    fn expired(&self) -> Option<Expired> {
        if let Some(expired) = self.expired.get() {
            return Some(*expired);
        }
        let lapse = self
            .lapse()
            .filter(|lapse| *lapse >= GATEWAY_EVICT_SELF_AFTER)?;
        Some(*self.expired.get_or_init(|| Expired {
            expiry: Expiry::HeartbeatLapsed,
            lapse,
        }))
    }

    /// Resolves once the lease has expired and this instance has let its
    /// sockets go: the instance must exit then, so peers can delete its rows
    /// and a new instance with a new id replaces it.
    pub fn lapsed(&self) -> WaitForCancellationFutureOwned {
        self.lapsed.clone().cancelled_owned()
    }

    /// How long ago the latest recorded heartbeat started.
    fn lapse(&self) -> Option<Duration> {
        self.renewed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .map(|renewal| renewal.elapsed())
    }

    fn renew(&self, renewal: Renewal) {
        *self.renewed.lock().unwrap_or_else(PoisonError::into_inner) = Some(renewal);
    }

    /// Expires the lease for good, however recent its latest heartbeat,
    /// because its registry entry was deleted.
    fn expire_for_deleted_entry(&self) {
        let lapse = self.lapse().unwrap_or_default();
        // A lease already expired keeps the cause found first.
        self.expired
            .set(Expired {
                expiry: Expiry::EntryDeleted,
                lapse,
            })
            .ok();
    }
}

/// How this instance's lease expired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Expired {
    expiry: Expiry,
    /// How long before the check that found it expired its latest recorded
    /// heartbeat started.
    lapse: Duration,
}

/// Why this instance's lease expired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
enum Expiry {
    /// A check found its latest recorded heartbeat started
    /// [GATEWAY_EVICT_SELF_AFTER] ago.
    HeartbeatLapsed,
    /// A heartbeat found its registry entry deleted.
    EntryDeleted,
}

/// This instance's place in the registry and what it has seen there, held
/// by its heartbeat loop.
#[derive(Debug)]
pub struct Registration {
    gateway: GatewayId,
    /// Unix milliseconds this instance booted, written with every heartbeat.
    booted_at: u64,
    /// The latest heartbeat written, which the next one must exceed.
    heartbeat_at: u64,
    observer: RegistryObserver,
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

#[tracing::instrument(
    name = "connection_gateway.register_gateway",
    skip_all,
    fields(gateway_id = %gateway),
    err
)]
async fn register_inner(
    registry: &dyn GatewayRegistry,
    gateway: GatewayId,
    connections: &ConnectionManager,
) -> Result<Registration> {
    let renewal = Renewal::now();
    let booted_at = renewal.unix_millis;
    let write = tracing::info_span!(
        "connection_gateway.register_gateway.write",
        otel.status_code = tracing::field::Empty,
        otel.status_description = tracing::field::Empty,
    );
    bounded(registry.register(&gateway, booted_at))
        .instrument(write.clone())
        .await
        .inspect_err(|error| record_span_error(&write, error))?;
    drop(write);
    connections.lease().renew(renewal);
    let mut registration = Registration {
        gateway,
        booted_at,
        heartbeat_at: booted_at,
        observer: RegistryObserver::default(),
    };
    read_registry(registry, &mut registration.observer, connections)
        .await
        .inspect_err(|error| {
            tracing::warn!(error = ?error, "failed to read the gateway registry at startup");
        })
        .ok();
    Ok(registration)
}

/// Keeps this instance alive in the registry and the registry snapshot
/// current, until `shutdown` or until its lease lapses, which it signals
/// through [Lease::lapsed]. Spawn it on a `TaskTracker` after [register].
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
        if heartbeat_round(&*registry, &mut registration, &connections)
            .await
            .is_break()
        {
            break;
        }
    }
}

/// One heartbeat: record this instance, read the registry, and forget
/// instances long dead. Breaks once the lease has expired, checked before
/// and after the heartbeat is recorded (which expires it if the entry was
/// deleted), having let this instance's sockets go. Every call is bounded,
/// so a round ends within a few [BACKGROUND_CALL_TIMEOUT]s.
#[tracing::instrument(
    name = "connection_gateway.gateway_heartbeat",
    skip_all,
    fields(gateway_id = %registration.gateway)
)]
pub(crate) async fn heartbeat_round(
    registry: &dyn GatewayRegistry,
    registration: &mut Registration,
    connections: &ConnectionManager,
) -> ControlFlow<()> {
    if let Some(expired) = connections.lease().expired() {
        // Paused, or a round that overran: no heartbeat landed in time,
        // and one recorded now would not undo what peers may have judged.
        exit_expired(connections, expired).await;
        return ControlFlow::Break(());
    }
    if let Err(expired) = renew(registry, registration, connections.lease()).await {
        exit_expired(connections, expired).await;
        return ControlFlow::Break(());
    }
    let Some(snapshot) = read_registry(registry, &mut registration.observer, connections)
        .await
        .inspect_err(|error| {
            tracing::warn!(error = ?error, "failed to read the gateway registry");
        })
        .ok()
    else {
        return ControlFlow::Continue(());
    };
    forget_long_dead(registry, &snapshot).await;
    ControlFlow::Continue(())
}

/// Records a heartbeat, later than the last one written. Fails with the
/// expiry if, once the call returns, the latest recorded heartbeat started
/// [GATEWAY_EVICT_SELF_AFTER] ago or more: then the gap between the two
/// heartbeats peers saw land may have been long enough for them to judge
/// this instance dead, and it must not carry on. Fails too, expiring the
/// lease, if the entry was deleted: peers count its absence towards judging
/// this instance dead, and none must do so while it serves.
async fn renew(
    registry: &dyn GatewayRegistry,
    registration: &mut Registration,
    lease: &Lease,
) -> Result<(), Expired> {
    let span = tracing::info_span!(
        "connection_gateway.gateway_heartbeat.renew",
        recorded = tracing::field::Empty,
        entry_deleted = tracing::field::Empty,
        lapse_ms = tracing::field::Empty,
    );
    let renewal = Renewal::now();
    let at = renewal
        .unix_millis
        .max(registration.heartbeat_at.saturating_add(1));
    let outcome =
        bounded(registry.record_heartbeat(&registration.gateway, registration.booted_at, at))
            .instrument(span.clone())
            .await
            .inspect_err(|error| {
                tracing::warn!(parent: &span, error = ?error, "failed to record gateway heartbeat");
            })
            .ok();
    let recorded = outcome == Some(Recorded::Held);
    let entry_deleted = outcome == Some(Recorded::EntryDeleted);
    span.record("recorded", recorded);
    span.record("entry_deleted", entry_deleted);
    span.record("lapse_ms", millis(lease.lapse().unwrap_or_default()));
    if entry_deleted {
        tracing::error!(
            parent: &span,
            "this gateway's registry entry was deleted, so peers may take it for dead; exiting"
        );
        lease.expire_for_deleted_entry();
    }
    if let Some(expired) = lease.expired() {
        return Err(expired);
    }
    if recorded {
        registration.heartbeat_at = at;
        lease.renew(renewal);
    }
    Ok(())
}

/// Lets every socket this instance holds go and signals [Lease::lapsed].
/// The lease already refuses new sockets; this closes the open ones, so
/// their clients reconnect to an instance peers can reach, and deletes their
/// rows as far as one [BACKGROUND_CALL_TIMEOUT] allows. Rows it leaves name
/// this instance, which never heartbeats again: once peers judge it dead, a
/// send that finds one skips it and may queue it for pruning.
async fn exit_expired(connections: &ConnectionManager, expired: Expired) {
    let expiry: &'static str = expired.expiry.into();
    let lapse = expired.lapse;
    let span = tracing::info_span!(
        "connection_gateway.gateway_heartbeat.exit_expired",
        expiry,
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
    tracing::error!(
        parent: &span,
        expiry,
        lapse_ms = millis(lapse),
        dropped = dropped.dropped,
        undeleted = dropped.undeleted,
        error = ?dropped.error,
        "gateway lease expired, so peers may take this gateway for dead; exiting"
    );
    connections.lease().lapsed.cancel();
}

/// Reads the registry, judges it, and hands the snapshot to sends.
async fn read_registry(
    registry: &dyn GatewayRegistry,
    observer: &mut RegistryObserver,
    connections: &ConnectionManager,
) -> Result<RegistrySnapshot> {
    let span = tracing::info_span!(
        "connection_gateway.gateway_heartbeat.read",
        gateway_count = tracing::field::Empty,
        dead_gateway_count = tracing::field::Empty,
        heard_of_count = tracing::field::Empty,
        otel.status_code = tracing::field::Empty,
        otel.status_description = tracing::field::Empty,
    );
    observer.hear(connections.take_heard_of());
    span.record("heard_of_count", observer.heard_of.len());
    let read_at = Instant::now();
    let taken_at = unix_millis();
    let records = bounded(registry.gateways())
        .instrument(span.clone())
        .await
        .inspect_err(|error| {
            record_span_error(&span, error);
            observer.read_failed();
        })?;
    let snapshot = observer.observe(read_at, Instant::now(), taken_at, records);
    span.record("gateway_count", snapshot.gateways.len());
    span.record("dead_gateway_count", snapshot.dead.len());
    connections.publish_registry_snapshot(snapshot.clone());
    Ok(snapshot)
}

/// Deletes up to [GATEWAY_FORGET_LIMIT_PER_ROUND] entries of instances
/// judged dead whose last heartbeat is [GATEWAY_FORGET_AFTER] old. An entry
/// without a readable heartbeat is never forgotten.
async fn forget_long_dead(registry: &dyn GatewayRegistry, snapshot: &RegistrySnapshot) {
    let forgettable = snapshot.forgettable();
    if forgettable.is_empty() {
        return;
    }
    let span = tracing::info_span!(
        "connection_gateway.gateway_heartbeat.forget",
        forgettable_count = forgettable.len(),
        timed_out = tracing::field::Empty,
        failed_count = tracing::field::Empty,
        otel.status_code = tracing::field::Empty,
        otel.status_description = tracing::field::Empty,
    );
    let attempted = forgettable.len();
    // At most [GATEWAY_FORGET_LIMIT_PER_ROUND], so all at once.
    let finished: Result<Vec<Result<()>>> = bounded(async {
        Ok(join_all(
            forgettable
                .iter()
                .map(|(gateway, heartbeat_at)| registry.forget(gateway, *heartbeat_at)),
        )
        .await)
    })
    .instrument(span.clone())
    .await;
    span.record("timed_out", finished.is_err());
    let results = match finished {
        Ok(results) => results,
        // No delete's outcome is known: any of them may have landed.
        Err(timeout) => {
            record_span_error(&span, &timeout);
            tracing::warn!(
                parent: &span,
                error = ?timeout,
                attempted,
                "forgetting dead gateways timed out; which were forgotten is unknown"
            );
            return;
        }
    };

    let mut errors = results.into_iter().filter_map(Result::err);
    let Some(first_error) = errors.next() else {
        return;
    };
    let failed = 1 + errors.count();
    span.record("failed_count", failed);
    record_span_error(&span, &first_error);
    tracing::warn!(
        parent: &span,
        error = ?first_error,
        failed,
        attempted,
        "failed to forget dead gateways"
    );
}
