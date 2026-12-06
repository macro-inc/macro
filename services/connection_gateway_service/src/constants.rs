use axum::http::HeaderValue;
use std::time::Duration;

pub const ORIGINS: [HeaderValue; 23] = [
    HeaderValue::from_static("http://localhost:3000"),
    HeaderValue::from_static("http://localhost:3001"),
    HeaderValue::from_static("http://localhost:3002"),
    HeaderValue::from_static("http://localhost:3003"),
    HeaderValue::from_static("http://localhost:3004"),
    HeaderValue::from_static("http://localhost:3005"),
    HeaderValue::from_static("http://localhost:3006"),
    HeaderValue::from_static("http://localhost:3007"),
    HeaderValue::from_static("http://localhost:3008"),
    HeaderValue::from_static("http://localhost:3009"),
    HeaderValue::from_static("http://host.local:3000"),
    HeaderValue::from_static("https://app-dev.macro.com"),
    HeaderValue::from_static("https://app-staging.macro.com"),
    HeaderValue::from_static("https://app-prod.macro.com"),
    HeaderValue::from_static("https://app.macro.com"),
    HeaderValue::from_static("https://website-dev.macro.com"),
    HeaderValue::from_static("https://website-staging.macro.com"),
    HeaderValue::from_static("https://website-prod.macro.com"),
    HeaderValue::from_static("https://dev.macro.com"),
    HeaderValue::from_static("https://staging.macro.com"),
    HeaderValue::from_static("https://prod.macro.com"),
    HeaderValue::from_static("https://www.macro.com"),
    HeaderValue::from_static("https://macro.com"),
];

/// The default timeout threshold is 1 minute
pub const DEFAULT_TIMEOUT_THRESHOLD: u64 = 60_000;

/// Emit diagnostics while a websocket queue or write remains blocked this long.
pub(crate) const SLOW_WEBSOCKET_OPERATION_THRESHOLD: Duration = Duration::from_secs(1);

/// How often a connection re-checks that its user can still view each entity
/// it is subscribed to.
pub(crate) const GRANT_REVALIDATION_INTERVAL: Duration = Duration::from_secs(300);

/// How often a gateway instance records in the registry that it is alive,
/// and reads which other instances are.
pub(crate) const GATEWAY_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);

/// The longest one connection table call made in the background (a heartbeat
/// round's, the orphan pruner's, an instance dropping its connections) may
/// take, so a hung call cannot hold back the work after it.
pub(crate) const BACKGROUND_CALL_TIMEOUT: Duration = Duration::from_secs(10);

/// The longest gap, from the end of one registry read to the start of the
/// next, across which a missing entry counts as missing all along: one
/// round, with its heartbeat call timing out, and margin. A longer gap, or
/// a failed read between the two however short the gap, starts the count of
/// a missing entry again.
pub(crate) const GATEWAY_READ_GAP_LIMIT: Duration = Duration::from_secs(
    GATEWAY_HEARTBEAT_INTERVAL.as_secs() + 2 * BACKGROUND_CALL_TIMEOUT.as_secs(),
);

/// A gateway instance this instance has seen no new heartbeat from for this
/// long, by its own monotonic clock across its registry reads, is dead: sends
/// skip and delete the connection rows it left behind. Ten missed
/// heartbeats, so a slow write or a short registry outage never reads as a
/// death.
pub(crate) const GATEWAY_DEAD_AFTER: Duration = Duration::from_secs(300);

/// An instance whose last recorded heartbeat started this long ago exits, so
/// it holds no socket by the time others can take it for dead. Half of
/// [GATEWAY_DEAD_AFTER]: the rounds, their timeouts and clock drift fit in
/// the other half.
pub(crate) const GATEWAY_EVICT_SELF_AFTER: Duration = Duration::from_secs(150);

/// A registry snapshot older than this, by this instance's monotonic clock,
/// says nothing about who is alive now, so no row is judged orphaned from it.
pub(crate) const GATEWAY_SNAPSHOT_MAX_AGE: Duration = Duration::from_secs(120);

/// Registry entries of instances dead this long, by the times they wrote,
/// are deleted. An instance that is gone from the registry stays dead to a
/// reader that saw it die, and one that only hears of it from a row watches
/// for [GATEWAY_DEAD_AFTER] before judging it.
pub(crate) const GATEWAY_FORGET_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// The most dead registry entries one heartbeat round deletes.
pub(crate) const GATEWAY_FORGET_LIMIT_PER_ROUND: usize = 16;

/// The most gateway ids, named by rows but missing from the registry, that
/// sends report for the next registry read to watch.
pub(crate) const GATEWAY_HEARD_OF_CAPACITY: usize = 1024;

/// The most gateway instances one instance watches, registry entries and
/// ones only heard of together. One the registry holds is watched for as
/// long as it does; one missing from it, for at most [GATEWAY_FORGET_AFTER].
/// At the bound, an instance the registry holds takes the place of one
/// judged dead and gone from it; past that, no more are watched or heard
/// of, and their rows are relayed to.
pub(crate) const GATEWAY_OBSERVED_CAPACITY: usize = 8 * 1024;

/// Clock skew allowed between instances where a row's times are compared
/// with another instance's: a row is judged only if it was last written at
/// least this long before the registry read.
pub(crate) const GATEWAY_CLOCK_SKEW_MARGIN: Duration = Duration::from_secs(60);

/// Concurrent deletes when the pruner deletes orphaned rows or an instance
/// drops all of its connections.
pub(crate) const CONNECTION_CLEANUP_CONCURRENCY: usize = 16;

/// The most orphaned rows one send hands to the pruner. Every orphaned row
/// is skipped either way; the cap bounds what one send queues.
pub(crate) const ORPHAN_PRUNE_LIMIT_PER_SEND: usize = 128;

/// The most of a send's orphaned rows the ledger looks at, under its lock,
/// to find ones to queue. Each send starts at a point drawn afresh, so any
/// send may reach any row and no fixed interleaving of sends keeps one out.
/// Coverage is by chance, with no time bound: an entity sent to rarely, or
/// only while the pruner's queue is full, may keep its orphans, skipped, a
/// while longer.
pub(crate) const ORPHAN_PRUNE_SCAN_LIMIT_PER_SEND: usize = 2 * ORPHAN_PRUNE_LIMIT_PER_SEND;

/// The most rows the orphan ledger remembers, queued or attempted, so it
/// stays bounded. Past it, it forgets the attempted ones, and at worst a row
/// is deleted twice.
pub(crate) const ORPHAN_PRUNE_DEDUPE_CAPACITY: usize = 8 * 1024;

/// Orphaned rows waiting for the pruner. A send whose rows don't fit leaves
/// them for a later send to queue.
pub(crate) const ORPHAN_PRUNE_QUEUE_CAPACITY: usize = 1024;

/// The most orphaned rows one pruner round deletes.
pub(crate) const ORPHAN_PRUNE_BATCH: usize = 128;

/// A row the pruner tried to delete this recently is not queued again:
/// concurrent sends to one entity read the same orphans.
pub(crate) const ORPHAN_PRUNE_DEDUPE_WINDOW: Duration = Duration::from_secs(60);
