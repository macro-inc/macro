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

/// A gateway instance whose last heartbeat is this old is dead: a send skips
/// and deletes the connection rows it left behind. Ten missed heartbeats, so a
/// slow write or a short registry outage never reads as a death.
pub(crate) const GATEWAY_DEAD_AFTER: Duration = Duration::from_secs(300);

/// An instance whose own heartbeat lapsed this long may have been taken for
/// dead and had its rows deleted, so it drops its sockets to make their
/// clients reconnect with fresh rows. Half of [GATEWAY_DEAD_AFTER], so clock
/// skew between instances cannot open a gap between the two.
pub(crate) const GATEWAY_EVICT_SELF_AFTER: Duration = Duration::from_secs(150);

/// A registry snapshot older than this says nothing about who is alive now,
/// so no row is judged orphaned from it.
pub(crate) const GATEWAY_SNAPSHOT_MAX_AGE: Duration = Duration::from_secs(120);

/// Registry entries of instances dead this long are deleted. By then every
/// row they left that anyone still sends to has been judged orphaned.
pub(crate) const GATEWAY_FORGET_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// Rows written before instances recorded themselves carry no gateway id.
/// They are orphans once a registered instance has been up this long: a
/// rollout replaces every older instance well within it.
pub(crate) const UNREGISTERED_ROW_GRACE: Duration = Duration::from_secs(60 * 60);

/// Clock skew allowed between instances when deciding that a row was written
/// before a registry snapshot was read.
pub(crate) const GATEWAY_CLOCK_SKEW_MARGIN: Duration = Duration::from_secs(30);

/// Concurrent deletes when a send prunes orphaned rows or an instance drops
/// all of its connections.
pub(crate) const CONNECTION_CLEANUP_CONCURRENCY: usize = 16;

/// The most orphaned rows one send deletes. Every orphaned row is skipped
/// either way; the cap only bounds what the first sends after a death spend
/// on deletes, leaving the rest to the sends after them.
pub(crate) const ORPHAN_PRUNE_LIMIT_PER_SEND: usize = 128;
