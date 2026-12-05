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

/// A gateway instance whose last heartbeat was this old when the registry
/// was read is dead: sends skip and delete the connection rows it left
/// behind. Ten missed heartbeats, so a slow write or a short registry outage
/// never reads as a death.
pub(crate) const GATEWAY_DEAD_AFTER: Duration = Duration::from_secs(300);

/// An instance that has recorded no heartbeat for this long drops its
/// sockets and refuses new ones until it records one, so it holds no socket
/// by the time others can take it for dead. Half of [GATEWAY_DEAD_AFTER]:
/// the rounds, their timeouts and clock skew fit in the other half.
pub(crate) const GATEWAY_EVICT_SELF_AFTER: Duration = Duration::from_secs(150);

/// A registry snapshot older than this says nothing about who is alive now,
/// so no row is judged orphaned from it.
pub(crate) const GATEWAY_SNAPSHOT_MAX_AGE: Duration = Duration::from_secs(120);

/// Registry entries of instances dead this long are deleted.
pub(crate) const GATEWAY_FORGET_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// The most dead registry entries one heartbeat round deletes.
pub(crate) const GATEWAY_FORGET_LIMIT_PER_ROUND: usize = 16;

/// A row naming an instance the registry does not hold is orphaned once it
/// is this old. Rows of a forgotten instance are older than
/// [GATEWAY_FORGET_AFTER]; an instance that registered after the registry
/// was read has only rows minutes old, whatever the clock skew.
pub(crate) const FORGOTTEN_GATEWAY_ROW_MIN_AGE: Duration = Duration::from_secs(12 * 60 * 60);

/// Rows written before instances recorded themselves carry no gateway id.
/// They are orphans once the oldest live registered instance has been up
/// this long, if they are older than it: a rollout replaces every older
/// instance well within it, and a rolled-back instance writes rows newer
/// than every registered one.
pub(crate) const UNREGISTERED_ROW_GRACE: Duration = Duration::from_secs(60 * 60);

/// Clock skew allowed between instances. A row is judged only against a
/// registry read taken at least this long after the row was written.
pub(crate) const GATEWAY_CLOCK_SKEW_MARGIN: Duration = Duration::from_secs(60);

/// Concurrent deletes when the pruner deletes orphaned rows or an instance
/// drops all of its connections.
pub(crate) const CONNECTION_CLEANUP_CONCURRENCY: usize = 16;

/// The most orphaned rows one send hands to the pruner. Every orphaned row
/// is skipped either way; the cap bounds what one send queues.
pub(crate) const ORPHAN_PRUNE_LIMIT_PER_SEND: usize = 128;

/// The most rows the pruner remembers handling, so the memory of
/// [ORPHAN_PRUNE_DEDUPE_WINDOW] stays bounded. Past it, it forgets them all,
/// and at worst deletes a row twice.
pub(crate) const ORPHAN_PRUNE_DEDUPE_CAPACITY: usize = 8 * 1024;

/// Orphaned rows waiting for the pruner. A send whose rows don't fit leaves
/// them for a later send to queue.
pub(crate) const ORPHAN_PRUNE_QUEUE_CAPACITY: usize = 1024;

/// The most orphaned rows one pruner round deletes.
pub(crate) const ORPHAN_PRUNE_BATCH: usize = 128;

/// A row the pruner handled this recently is not deleted again: concurrent
/// sends to one entity read and queue the same orphans.
pub(crate) const ORPHAN_PRUNE_DEDUPE_WINDOW: Duration = Duration::from_secs(60);
