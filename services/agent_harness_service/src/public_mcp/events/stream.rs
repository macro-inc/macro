//! `events/stream`: one held request pushing a subscription's events as
//! notifications until the client goes away.
//!
//! A compiled filter is read from the event stream service's live event
//! stream, one source per distinct `ids` among its alternatives
//! (`McpEventFilter::stream_groups`). Each source reconnects on its own,
//! resuming after the last event it gave while the service still holds it,
//! and reports the outage as a recoverable `notifications/events/error`.

use super::EventsRollout;
use super::dss::{EventSource, SourceError, SourceEvent, SourceItem, SourceStream};
use futures::StreamExt as _;
use futures::stream::{self, BoxStream};
use macro_user_id::user_id::MacroUserIdStr;
use mcp_auth_proxy::inbound::middleware::CredentialRecheck;
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use webhook_core::mcp::filter::{McpEventFilter, McpStreamGroup};

/// The `_meta` key the extension correlates a stream's notifications by.
pub(crate) const SUBSCRIPTION_ID_META: &str = "io.modelcontextprotocol/subscriptionId";
/// Heartbeat granted when the client suggests none (the spec's default).
pub(crate) const DEFAULT_HEARTBEAT: Duration = Duration::from_secs(30);
/// Shortest heartbeat granted.
pub(crate) const MIN_HEARTBEAT: Duration = Duration::from_secs(5);
/// Longest heartbeat granted: under the load balancer's idle timeout.
pub(crate) const MAX_HEARTBEAT: Duration = Duration::from_secs(45);
/// Event ids remembered to drop an event a second source also gave: as many
/// as the source retains for resuming, so a group catching up from it cannot
/// repeat one another group gave.
const RECENT_EVENT_IDS: usize = 4096;
/// A source that sends neither an event nor a heartbeat for this long has
/// stalled, even while its keep-alive comments hold the connection open.
const SOURCE_SILENCE: Duration = webhook_core::models::STREAM_HEARTBEAT_INTERVAL.saturating_mul(3);
/// First wait before reconnecting a source.
const FIRST_RETRY: Duration = Duration::from_millis(500);
/// Longest wait between reconnects.
const MAX_RETRY: Duration = Duration::from_secs(30);
/// The notification that carries one event.
const EVENT_NOTIFICATION: &str = "notifications/events/event";

/// Where a stream's notifications go.
pub(crate) trait NotificationSink: Send + Sync {
    /// Send one notification; an error means the client is gone.
    fn send(
        &self,
        method: &'static str,
        params: Value,
    ) -> impl Future<Output = Result<(), SinkClosed>> + Send;
}

/// The client is gone.
#[derive(Debug)]
pub(crate) struct SinkClosed;

impl NotificationSink for rmcp::service::Peer<rmcp::RoleServer> {
    async fn send(&self, method: &'static str, params: Value) -> Result<(), SinkClosed> {
        self.send_notification(rmcp::model::ServerNotification::CustomNotification(
            rmcp::model::CustomNotification::new(method, Some(params)),
        ))
        .await
        .map_err(|_| SinkClosed)
    }
}

/// How a stream ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum StreamEnd {
    /// The client cancelled or disconnected.
    Cancelled,
    /// A notification could not be sent.
    ClientGone,
    /// MCP Events was turned off for the user.
    Disabled,
    /// The credential the stream was opened with no longer authenticates its
    /// user: the API key was revoked, or the token expired.
    Revoked,
}

/// What one stream delivers.
pub(crate) struct StreamPlan {
    /// The subscription's event type name, which each occurrence carries.
    pub(crate) name: String,
    /// The JSON-RPC id of the `events/stream` request.
    pub(crate) subscription_id: Value,
    pub(crate) filter: McpEventFilter,
    pub(crate) interpretation: String,
    pub(crate) heartbeat: Duration,
}

/// Counts for the stream's closing log.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct StreamStats {
    pub(crate) delivered: u64,
    pub(crate) source_errors: u64,
}

/// A stream's sources, opened from the stream's start.
pub(crate) struct OpenedSources {
    /// Minted before the first source opened: where a source lost before
    /// its first event resumes from, and the oldest event a resumed source
    /// may give, since resuming replays a few seconds from before the
    /// cursor.
    opened_at: uuid::Uuid,
    groups: Vec<(McpStreamGroup, SourceStream)>,
}

impl OpenedSources {
    /// How many sources the stream reads.
    pub(crate) fn len(&self) -> usize {
        self.groups.len()
    }
}

/// Open every source; an error here fails the request before any
/// notification, as the spec asks. Each opens from the stream's start, as a
/// resumed source does, so a source that falls behind ends and is resumed
/// instead of skipping events.
pub(crate) async fn open_sources(
    source: &Arc<dyn EventSource>,
    user: &MacroUserIdStr<'static>,
    filter: &McpEventFilter,
) -> Result<OpenedSources, SourceError> {
    let opened_at = uuid::Uuid::now_v7();
    let cursor = opened_at.to_string();
    let mut groups = Vec::new();
    for group in filter.stream_groups() {
        let stream = source.open(user, &group.source, Some(&cursor)).await?;
        groups.push((group, stream));
    }
    Ok(OpenedSources { opened_at, groups })
}

/// How often an open stream asks whether MCP Events is still on for its
/// user, from the rollout's remembered answer, and whether the credential it
/// was opened with still authenticates them.
const ROLLOUT_RECHECK: Duration = Duration::from_secs(30);

/// What an open stream checks every [`ROLLOUT_RECHECK`] to go on.
pub(crate) struct StreamAccess {
    /// Whether MCP Events is still on for the user.
    pub(crate) rollout: Arc<dyn EventsRollout>,
    /// The credential the request authenticated with.
    pub(crate) credential: CredentialRecheck,
}

/// Deliver until the client goes away, MCP Events is turned off for the
/// user, or the credential the stream was opened with stops authenticating
/// them.
pub(crate) async fn run(
    sink: &impl NotificationSink,
    source: Arc<dyn EventSource>,
    access: StreamAccess,
    user: MacroUserIdStr<'static>,
    sources: OpenedSources,
    plan: StreamPlan,
    cancel: CancellationToken,
) -> (StreamEnd, StreamStats) {
    let mut stats = StreamStats::default();
    let meta = json!({ SUBSCRIPTION_ID_META: plan.subscription_id });
    let active = json!({
        "cursor": null,
        "truncated": false,
        "heartbeatMs": u64::try_from(plan.heartbeat.as_millis()).unwrap_or(u64::MAX),
        "_meta": {
            SUBSCRIPTION_ID_META: plan.subscription_id,
            "com.macro/filter": plan.filter,
            "com.macro/interpretation": plan.interpretation,
        },
    });
    let mut recheck = tokio::time::interval_at(
        tokio::time::Instant::now() + ROLLOUT_RECHECK,
        ROLLOUT_RECHECK,
    );
    recheck.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut check = RolloutCheck {
        rollout: &*access.rollout,
        credential: &access.credential,
        user: &user,
        recheck,
    };
    if let Err(end) = send(
        sink,
        &cancel,
        &mut check,
        "notifications/events/active",
        active,
    )
    .await
    {
        return (end, stats);
    }
    let opened_at = sources.opened_at;
    let mut merged = stream::select_all(sources.groups.into_iter().map(|(group, opened)| {
        group_stream(Arc::clone(&source), user.clone(), group, opened, opened_at)
    }));
    let mut recent = RecentIds::default();
    let heartbeat = tokio::time::sleep(plan.heartbeat);
    tokio::pin!(heartbeat);
    loop {
        let (method, params) = tokio::select! {
            biased;
            () = cancel.cancelled() => return (StreamEnd::Cancelled, stats),
            _ = check.recheck.tick() => match check.go_on(&cancel).await {
                Ok(()) => continue,
                Err(end) => return (end, stats),
            },
            item = merged.next() => match item {
                Some(GroupItem::Event(event)) => {
                    if !recent.insert(&event.event_id) {
                        continue;
                    }
                    (EVENT_NOTIFICATION, occurrence(&plan.name, event, &meta))
                }
                Some(GroupItem::Lost) => {
                    stats.source_errors += 1;
                    (
                        "notifications/events/error",
                        json!({
                            "error": {
                                "code": rmcp::model::ErrorCode::INTERNAL_ERROR.0,
                                "message": "UpstreamError",
                                "data": {"reason": "the event source disconnected; reconnecting"},
                            },
                            "_meta": meta,
                        }),
                    )
                }
                // Sources reconnect forever, so the merge never ends.
                None => return (StreamEnd::Cancelled, stats),
            },
            () = &mut heartbeat => (
                "notifications/events/heartbeat",
                json!({"cursor": null, "_meta": meta}),
            ),
        };
        if let Err(end) = send(sink, &cancel, &mut check, method, params).await {
            return (end, stats);
        }
        // Counted once the transport confirms the send; one cancelled while
        // pending is not counted, though rmcp may still write it.
        if method == EVENT_NOTIFICATION {
            stats.delivered += 1;
        }
        heartbeat
            .as_mut()
            .reset(tokio::time::Instant::now() + plan.heartbeat);
    }
}

/// The stream's periodic look at the user's MCP Events rollout and its
/// credential. The tick is
/// awaited in each `select!` and the check after it, so another branch never
/// drops a check half done.
struct RolloutCheck<'a> {
    rollout: &'a dyn EventsRollout,
    credential: &'a CredentialRecheck,
    user: &'a MacroUserIdStr<'static>,
    recheck: tokio::time::Interval,
}

impl RolloutCheck<'_> {
    /// Whether the stream may go on: MCP Events is still on for the user, and
    /// the credential it was opened with still authenticates them. A cancel
    /// ends a check still waiting on either answer, so a stalled lookup never
    /// holds the user's stream slot.
    async fn go_on(&self, cancel: &CancellationToken) -> Result<(), StreamEnd> {
        cancel
            .run_until_cancelled(self.allowed())
            .await
            .unwrap_or(Err(StreamEnd::Cancelled))
    }

    async fn allowed(&self) -> Result<(), StreamEnd> {
        if !self.rollout.access_for(self.user).await.events {
            return Err(StreamEnd::Disabled);
        }
        if !self.credential.0.still_valid().await {
            return Err(StreamEnd::Revoked);
        }
        Ok(())
    }
}

/// Sends one notification unless the request is cancelled, or a periodic
/// check ends the stream, first: a client that stops reading leaves a send
/// pending, and the user's stream slot is released only when [`run`] returns.
async fn send(
    sink: &impl NotificationSink,
    cancel: &CancellationToken,
    check: &mut RolloutCheck<'_>,
    method: &'static str,
    params: Value,
) -> Result<(), StreamEnd> {
    let sending = sink.send(method, params);
    tokio::pin!(sending);
    loop {
        tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(StreamEnd::Cancelled),
            _ = check.recheck.tick() => check.go_on(cancel).await?,
            sent = &mut sending => return sent.map_err(|_| StreamEnd::ClientGone),
        }
    }
}

/// The `EventOccurrence` of `event` for a subscription named `name`.
fn occurrence(name: &str, event: SourceEvent, meta: &Value) -> Value {
    let timestamp = uuid::Uuid::parse_str(&event.event_id)
        .ok()
        .and_then(|id| id.get_timestamp())
        .and_then(|timestamp| {
            let (seconds, nanos) = timestamp.to_unix();
            chrono::DateTime::from_timestamp(i64::try_from(seconds).ok()?, nanos)
        })
        .unwrap_or_else(chrono::Utc::now);
    json!({
        "eventId": event.event_id,
        "name": name,
        "timestamp": timestamp,
        "data": event.envelope,
        "cursor": null,
        "_meta": meta,
    })
}

/// What one source contributes to the stream.
#[derive(Debug)]
enum GroupItem {
    /// An event the group's filter matched.
    Event(SourceEvent),
    /// The source failed; it reconnects after a wait.
    Lost,
}

struct GroupState {
    source: Arc<dyn EventSource>,
    user: MacroUserIdStr<'static>,
    group: McpStreamGroup,
    current: Option<SourceStream>,
    last_event_id: Option<String>,
    opened_at: uuid::Uuid,
    /// Whether `current` may still be replaying events from before the
    /// stream opened: until its first heartbeat. Every source opens with a
    /// cursor, so each starts out resumed.
    resumed: bool,
    failures: u32,
}

impl GroupState {
    /// An event a resumed source replayed from before the stream opened.
    /// Ids are UUIDv7, so they compare by when they were minted.
    fn predates_stream(&self, event_id: &str) -> bool {
        self.resumed && uuid::Uuid::parse_str(event_id).is_ok_and(|id| id < self.opened_at)
    }
}

/// One source's matched events, reconnecting after failures.
fn group_stream(
    source: Arc<dyn EventSource>,
    user: MacroUserIdStr<'static>,
    group: McpStreamGroup,
    opened: SourceStream,
    opened_at: uuid::Uuid,
) -> BoxStream<'static, GroupItem> {
    let state = GroupState {
        source,
        user,
        group,
        current: Some(opened),
        // A group that loses its source before its first event resumes from
        // when the stream opened.
        last_event_id: Some(opened_at.to_string()),
        opened_at,
        resumed: true,
        failures: 0,
    };
    stream::unfold(state, |mut state| async move {
        loop {
            let Some(current) = state.current.as_mut() else {
                tokio::time::sleep(retry_delay(state.failures)).await;
                match state
                    .source
                    .open(
                        &state.user,
                        &state.group.source,
                        state.last_event_id.as_deref(),
                    )
                    .await
                {
                    Ok(opened) => {
                        state.current = Some(opened);
                        state.resumed = true;
                    }
                    Err(error) => {
                        tracing::warn!(error = ?error.0, "MCP events source reconnect failed");
                        state.failures = state.failures.saturating_add(1);
                        return Some((GroupItem::Lost, state));
                    }
                }
                continue;
            };
            let next = tokio::time::timeout(SOURCE_SILENCE, current.next())
                .await
                .unwrap_or_else(|_| {
                    Some(Err(SourceError(rootcause::report!(
                        "the event source sent nothing for {} s",
                        SOURCE_SILENCE.as_secs()
                    ))))
                });
            match next {
                Some(Ok(SourceItem::Event(event))) => {
                    state.failures = 0;
                    if state.predates_stream(&event.event_id) {
                        continue;
                    }
                    state.last_event_id = Some(event.event_id.clone());
                    // The source applied the group's ids, so the entity id
                    // is not compared again.
                    if state.group.filter.matches(
                        &event.name,
                        "",
                        &event.envelope,
                        state.user.as_ref(),
                    ) {
                        return Some((GroupItem::Event(event), state));
                    }
                }
                Some(Ok(SourceItem::Heartbeat)) => {
                    state.failures = 0;
                    // The source sends its replay before any heartbeat, so
                    // what follows is live; a live event minted on a clock
                    // behind ours may predate the stream and is still wanted.
                    state.resumed = false;
                }
                Some(Err(error)) => {
                    tracing::warn!(error = ?error.0, "MCP events source failed");
                    state.current = None;
                    state.failures = state.failures.saturating_add(1);
                    return Some((GroupItem::Lost, state));
                }
                None => {
                    state.current = None;
                    state.failures = state.failures.saturating_add(1);
                    return Some((GroupItem::Lost, state));
                }
            }
        }
    })
    .boxed()
}

/// Doubling from [`FIRST_RETRY`] to [`MAX_RETRY`].
fn retry_delay(failures: u32) -> Duration {
    FIRST_RETRY
        .saturating_mul(2u32.saturating_pow(failures.saturating_sub(1)))
        .min(MAX_RETRY)
}

/// The most recent event ids, oldest forgotten first.
#[derive(Default)]
struct RecentIds {
    order: VecDeque<String>,
    seen: HashSet<String>,
}

impl RecentIds {
    /// Remember `id`; false when it was already remembered.
    fn insert(&mut self, id: &str) -> bool {
        if self.seen.contains(id) {
            return false;
        }
        if self.order.len() >= RECENT_EVENT_IDS
            && let Some(oldest) = self.order.pop_front()
        {
            self.seen.remove(&oldest);
        }
        self.order.push_back(id.to_owned());
        self.seen.insert(id.to_owned());
        true
    }
}
