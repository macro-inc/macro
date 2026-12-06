//! Opening and running one live stream.
//!
//! A stream registers with the [`Registry`] first, then (when it asks to
//! resume) replays the events this process' [`StreamFeed`] kept, resolving
//! each one's audience at replay time, then delivers live events the fan-out
//! hands it, skipping any the replay already considered. It ends when the
//! client leaves, when it falls behind (`lagged`), when its credential stops
//! validating or its bot is deleted (`revoked`), or at shutdown.
//!
//! Every SSE id is the event's broker id (a UUIDv7). Any stream, flagged or
//! not, can ask to `resume=true` with a `Last-Event-ID` (the agent runtimes
//! and the SDK do): it replays the kept events minted or published from
//! [`RESUME_LOOKBACK`] before that id on, except that event itself, at most
//! the last [`FEED_RETENTION`], before going live (on a freshly started
//! process, once its feed is filled). It is never refused: an id
//! this service cannot read opens the stream live, and an older one replays
//! what is kept. Such a stream closes as lagged when it falls behind, so its
//! client resumes and replays what it missed. Longer catch-up is what
//! webhooks are for.
//!
//! Family wildcards and preview events need the `public-event-stream` flag.
//! Without it `*` matches every stable event and `family.*` is a literal
//! name.
//!
//! Every stream passes on the consumer's heartbeats
//! ([`StreamItem::Heartbeat`]), after the events before them.

#[cfg(test)]
mod test;

use crate::domain::access::{AudienceResolver, Candidate};
use crate::domain::feed::{
    FEED_RETENTION, FILL_WAIT, FeedEntry, FeedSeq, RESUME_LOOKBACK, StreamFeed, uuid_v7_ms,
};
use crate::domain::filters::{
    self, FilterSubject, MAX_STREAM_FILTERS, MAX_WEBHOOK_FILTERS, WebhookFilters, WildcardSupport,
    validate_filters,
};
use crate::domain::models::{
    CloseReason, ControlEvent, PrincipalKind, StreamItem, StreamPrincipal, WebhookScope,
};
use crate::domain::ports::{
    AccessDirectory, ContactDirectory, CredentialCheck, GithubClaims, LimitKey, NoTeamAgents,
    PreviewFlag, StreamLimiter, TeamAgentDirectory, TeamDirectory,
};
use crate::domain::registry::{Delivery, Fed, Registration, Registry, StreamId, eligible};
use futures::stream::BoxStream;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot};
use tokio_stream::wrappers::ReceiverStream;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;
use uuid::Uuid;

/// How often an open stream re-validates its credential and renews its
/// concurrency lease.
pub const REVALIDATE_INTERVAL: Duration = Duration::from_secs(60);

/// Window in which high-frequency events are coalesced per entity.
pub const COALESCE_WINDOW: Duration = Duration::from_secs(1);

/// Events coalesced per entity per stream: the first in a window is sent at
/// once, the latest of the rest when the window ends.
pub const COALESCED_EVENTS: &[&str] = &["document.interaction", "document.content_changed"];

/// Longest a credential check or lease renewal may take.
const CHECK_TIMEOUT: Duration = Duration::from_secs(5);

/// Items buffered between a stream's task and its transport.
const TRANSPORT_BUFFER: usize = 16;

/// A request to open a stream.
pub struct OpenStream {
    /// Who is opening it.
    pub principal: StreamPrincipal,
    /// Personal or team workspace.
    pub scope: WebhookScope,
    /// What it delivers.
    pub filters: WebhookFilters,
    /// The `Last-Event-ID` of a request that asked to `resume=true`: the
    /// broker id of the last event the client saw. Never refused.
    pub resume: Option<String>,
    /// Re-validates the credential while the stream is open.
    pub credential: Arc<dyn CredentialCheck>,
}

/// Where a stream's replay starts: every kept event minted or published at
/// or after `since_ms` except `event_id`, the one the client named.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ReplayFrom {
    since_ms: u64,
    event_id: String,
}

/// Why a stream could not be opened.
#[derive(Debug, thiserror::Error)]
pub enum StreamError {
    /// The filters or scope are invalid.
    #[error("{0}")]
    BadRequest(String),
    /// The credential may not open streams (harness, internal).
    #[error("this credential cannot open event streams")]
    Forbidden,
    /// The feature is not enabled for this user.
    #[error("not found")]
    NotEnabled,
    /// The credential already holds as many streams as it may.
    #[error("too many concurrent event streams for this credential")]
    TooManyStreams,
    /// Adapter failure.
    #[error("internal stream failure")]
    Internal(rootcause::Report),
}

/// What the stream service needs, shared by every stream.
pub struct StreamService<A, T, C, G, P, Lim> {
    registry: Arc<Registry>,
    resolver: Arc<AudienceResolver<A, T, C, G>>,
    feed: Arc<StreamFeed>,
    preview: Arc<P>,
    limiter: Arc<Lim>,
    team_agents: Arc<dyn TeamAgentDirectory>,
}

impl<A, T, C, G, P, Lim> Clone for StreamService<A, T, C, G, P, Lim> {
    fn clone(&self) -> Self {
        Self {
            registry: self.registry.clone(),
            resolver: self.resolver.clone(),
            feed: self.feed.clone(),
            preview: self.preview.clone(),
            limiter: self.limiter.clone(),
            team_agents: self.team_agents.clone(),
        }
    }
}

/// Inbound port for opening live event streams.
pub trait EventStreamService: Clone + Send + Sync + 'static {
    /// Open a stream.
    fn open_stream(
        &self,
        request: OpenStream,
    ) -> impl Future<Output = Result<BoxStream<'static, StreamItem>, StreamError>> + Send;

    /// Whether the user may read preview surfaces (catalog, preview events).
    fn preview_enabled(&self, principal: &StreamPrincipal) -> impl Future<Output = bool> + Send;
}

impl<A, T, C, G, P, Lim> StreamService<A, T, C, G, P, Lim> {
    /// Create the stream service.
    pub fn new(
        registry: Arc<Registry>,
        resolver: Arc<AudienceResolver<A, T, C, G>>,
        feed: Arc<StreamFeed>,
        preview: Arc<P>,
        limiter: Arc<Lim>,
    ) -> Self {
        Self {
            registry,
            resolver,
            feed,
            preview,
            limiter,
            team_agents: Arc::new(NoTeamAgents),
        }
    }

    /// Tell agent teammates' streams from others, so their deliveries carry
    /// the publisher's trace. Without it no stream does.
    #[must_use]
    pub fn with_team_agents(mut self, team_agents: Arc<dyn TeamAgentDirectory>) -> Self {
        self.team_agents = team_agents;
        self
    }
}

/// The concurrency limits a principal's streams count against.
pub fn limit_keys(principal: &StreamPrincipal) -> Vec<LimitKey> {
    match &principal.kind {
        PrincipalKind::User { user, api_key } => {
            let mut keys = vec![LimitKey::User(user.as_ref().to_owned())];
            if *api_key {
                keys.push(LimitKey::ApiKey(principal.credential_id.clone()));
            }
            keys
        }
        PrincipalKind::AccountManager { user } => vec![
            LimitKey::User(user.as_ref().to_owned()),
            LimitKey::ApiKey(principal.credential_id.clone()),
        ],
        // A bot's or harness's streams count against that credential only,
        // never against the user it acts for.
        PrincipalKind::Bot { bot_id, .. } => vec![LimitKey::Bot(*bot_id)],
        PrincipalKind::Harness { harness_id, .. } => vec![LimitKey::Harness(*harness_id)],
    }
}

/// Where a `resume=true` request replays from, if anywhere: never an error.
fn requested_replay(raw: &str, now_ms: u64) -> Option<ReplayFrom> {
    let Some(id) = Uuid::parse_str(raw.trim()).ok() else {
        tracing::info!("ignoring an unreadable Last-Event-ID; the stream opens live");
        return None;
    };
    let Some(minted_ms) = uuid_v7_ms(id) else {
        tracing::info!("ignoring a Last-Event-ID that is not a UUIDv7; the stream opens live");
        return None;
    };
    let lookback = u64::try_from(RESUME_LOOKBACK.as_millis()).unwrap_or(u64::MAX);
    let window = u64::try_from(FEED_RETENTION.as_millis()).unwrap_or(u64::MAX);
    Some(ReplayFrom {
        since_ms: minted_ms
            .saturating_sub(lookback)
            .max(now_ms.saturating_sub(window)),
        event_id: id.to_string(),
    })
}

impl<A, T, C, G, P, Lim> EventStreamService for StreamService<A, T, C, G, P, Lim>
where
    A: AccessDirectory,
    T: TeamDirectory,
    C: ContactDirectory,
    G: GithubClaims,
    P: PreviewFlag,
    Lim: StreamLimiter,
{
    async fn preview_enabled(&self, principal: &StreamPrincipal) -> bool {
        self.preview.enabled_for(principal.kind.user()).await
    }

    #[tracing::instrument(
        name = "events.stream.open",
        skip_all,
        err(level = tracing::Level::INFO),
        fields(
            principal.kind = request.principal.kind.as_str(),
            credential.id = %request.principal.credential_id,
            scope = %request.scope,
            filter_count = request.filters.len(),
            preview = tracing::field::Empty,
            resumed = tracing::field::Empty,
            traced = tracing::field::Empty,
            resume_age_ms = tracing::field::Empty,
            stream.id = tracing::field::Empty,
        )
    )]
    async fn open_stream(
        &self,
        request: OpenStream,
    ) -> Result<BoxStream<'static, StreamItem>, StreamError> {
        let span = tracing::Span::current();
        let preview = self.preview_enabled(&request.principal).await;
        span.record("preview", preview);

        // Everything new is behind the flag. An unflagged stream keeps the
        // original contract: 50 filters, no concurrency limit, no credential
        // re-check, no coalescing, and a full buffer skips rather than closes.
        let max_filters = if preview {
            MAX_STREAM_FILTERS
        } else {
            MAX_WEBHOOK_FILTERS
        };
        validate_filters(&request.filters, max_filters, preview)
            .map_err(|error| StreamError::BadRequest(error.0))?;

        let resume = request
            .resume
            .as_deref()
            .and_then(|raw| requested_replay(raw, now_ms()));
        if let Some(from) = &resume {
            span.record("resume_age_ms", now_ms().saturating_sub(from.since_ms));
        }
        span.record("resumed", resume.is_some());

        let principal = Arc::new(request.principal);
        if request.scope == WebhookScope::Team {
            let candidate = Candidate {
                principal: &principal,
                scope: request.scope,
                preview,
            };
            let workspace = self
                .resolver
                .workspace(&candidate)
                .await
                .map_err(StreamError::Internal)?;
            if workspace.is_none() {
                return Err(StreamError::BadRequest(
                    "team scope requires the user to belong to a team".to_string(),
                ));
            }
        }

        let lease_holder = uuid::Uuid::now_v7().to_string();
        let limit_keys = if preview {
            limit_keys(&principal)
        } else {
            Vec::new()
        };
        if self
            .limiter
            .acquire(&limit_keys, &lease_holder)
            .await
            .map_err(StreamError::Internal)?
            .is_some()
        {
            return Err(StreamError::TooManyStreams);
        }

        // Decided once: an account doesn't become an agent mid-stream. A
        // failed lookup sends no trace context, never the publisher's ids to
        // someone who isn't an agent.
        let traced = match self.team_agents.is_team_agent(principal.kind.user()).await {
            Ok(traced) => traced,
            Err(error) => {
                tracing::warn!(error = ?error, "failed to check whether the stream's user is an agent teammate");
                false
            }
        };
        span.record("traced", traced);

        let filters = Arc::new(request.filters);
        let subscription = self.registry.register(Registration {
            principal: principal.clone(),
            scope: request.scope,
            filters: filters.clone(),
            preview,
            // A stream that asked to resume can replay what it misses.
            close_when_behind: preview || resume.is_some(),
        });
        span.record("stream.id", subscription.id);
        crate::metrics::metrics().open_streams.add(1, &[]);

        let (transport, items) = mpsc::channel(TRANSPORT_BUFFER);
        let task = StreamTask {
            service: self.clone(),
            id: subscription.id,
            principal,
            scope: request.scope,
            filters,
            preview,
            traced,
            credential: request.credential,
            lease_holder,
            limit_keys,
            transport,
            last_sent: None,
            replayed_through: None,
            coalescing: HashMap::new(),
            delivered: 0,
            opened: Instant::now(),
        };
        tokio::spawn(task.run(resume, subscription.deliveries, subscription.closed));

        Ok(Box::pin(ReceiverStream::new(items)))
    }
}

/// A coalesced event waiting for its window to end.
struct Coalescing {
    window_ends: tokio::time::Instant,
    pending: Option<Delivery>,
}

/// Why sending to the transport stopped.
enum Stop {
    Closed(CloseReason),
}

struct StreamTask<A, T, C, G, P, Lim> {
    service: StreamService<A, T, C, G, P, Lim>,
    id: StreamId,
    principal: Arc<StreamPrincipal>,
    scope: WebhookScope,
    filters: Arc<WebhookFilters>,
    preview: bool,
    /// Whether the stream is an agent teammate's: its deliveries carry the
    /// publisher's trace.
    traced: bool,
    credential: Arc<dyn CredentialCheck>,
    lease_holder: String,
    limit_keys: Vec<LimitKey>,
    transport: mpsc::Sender<StreamItem>,
    /// The broker id of the last event sent: where a lagged client resumes.
    last_sent: Option<String>,
    /// The last feed sequence the replay considered, sent or not: live
    /// deliveries up to it are skipped.
    replayed_through: Option<FeedSeq>,
    coalescing: HashMap<(String, String), Coalescing>,
    delivered: u64,
    opened: Instant,
}

impl<A, T, C, G, P, Lim> StreamTask<A, T, C, G, P, Lim>
where
    A: AccessDirectory,
    T: TeamDirectory,
    C: ContactDirectory,
    G: GithubClaims,
    P: PreviewFlag,
    Lim: StreamLimiter,
{
    async fn run(
        mut self,
        resume: Option<ReplayFrom>,
        mut deliveries: mpsc::Receiver<Fed>,
        mut closed: oneshot::Receiver<CloseReason>,
    ) {
        let Stop::Closed(reason) = self.stream(resume, &mut deliveries, &mut closed).await;
        self.finish(reason).await;
    }

    async fn stream(
        &mut self,
        resume: Option<ReplayFrom>,
        deliveries: &mut mpsc::Receiver<Fed>,
        closed: &mut oneshot::Receiver<CloseReason>,
    ) -> Stop {
        if let Some(from) = resume
            && let Err(stop) = self.replay(from, closed).await
        {
            return stop;
        }
        // Live events the replay already considered are skipped: the
        // fan-out can still be handing out events the feed kept before the
        // replay read it.
        let replayed_through = self.replayed_through;

        let mut revalidate = tokio::time::interval_at(
            tokio::time::Instant::now() + REVALIDATE_INTERVAL,
            REVALIDATE_INTERVAL,
        );
        loop {
            let next_window = self
                .coalescing
                .values()
                .map(|coalescing| coalescing.window_ends)
                .min();
            tokio::select! {
                biased;
                () = self.transport.closed() => return Stop::Closed(CloseReason::Client),
                reason = &mut *closed => {
                    return Stop::Closed(reason.unwrap_or(CloseReason::Shutdown));
                }
                fed = deliveries.recv() => {
                    let delivery = match fed {
                        None => return Stop::Closed(CloseReason::Shutdown),
                        Some(Fed::Heartbeat) => {
                            if let Err(stop) = self.transmit(StreamItem::Heartbeat, closed).await {
                                return stop;
                            }
                            continue;
                        }
                        Some(Fed::Event(delivery)) => delivery,
                    };
                    if replayed_through.is_some_and(|through| delivery.seq <= through) {
                        continue;
                    }
                    if let Err(stop) = self.offer(delivery, closed).await {
                        return stop;
                    }
                }
                _ = revalidate.tick(), if self.preview => {
                    if let Err(stop) = self.revalidate().await {
                        return stop;
                    }
                }
                () = sleep_until(next_window) => {
                    if let Err(stop) = self.flush_windows(closed).await {
                        return stop;
                    }
                }
            }
        }
    }

    /// Replay the feed's events from `from`, resolving access at replay
    /// time, once a freshly started process has filled its feed.
    async fn replay(
        &mut self,
        from: ReplayFrom,
        closed: &mut oneshot::Receiver<CloseReason>,
    ) -> Result<(), Stop> {
        // Live events consumed meanwhile wait in the stream's buffer and are
        // skipped after the replay, which covers them.
        tokio::select! {
            biased;
            reason = &mut *closed => {
                return Err(Stop::Closed(reason.unwrap_or(CloseReason::Shutdown)));
            }
            filled = self.service.feed.wait_filled(FILL_WAIT) => {
                if !filled {
                    tracing::warn!(stream.id = self.id, "the feed is still filling; replaying what it holds");
                }
            }
        }
        let replay = self
            .service
            .feed
            .since(from.since_ms, &from.event_id, now_ms());
        self.replayed_through = Some(replay.through);
        for entry in replay.entries {
            if let Some(delivery) = self.replayable(&entry).await? {
                self.offer(delivery, closed).await?;
            }
        }
        Ok(())
    }

    /// A replayed event, if this stream may receive it now.
    async fn replayable(&self, entry: &FeedEntry) -> Result<Option<Delivery>, Stop> {
        let trace = entry.trace.clone().filter(|_| self.traced).filter(has_span);
        let subject = FilterSubject {
            event_name: &entry.event.event_name,
            entity_type: &entry.event.entity_type,
            entity_id: &entry.event.entity_id,
        };
        if !filters::any_accepts(
            &self.filters,
            subject,
            WildcardSupport::for_stream(self.preview),
        ) {
            return Ok(None);
        }
        if !eligible(&self.principal, self.preview, &entry.event, entry.stage) {
            return Ok(None);
        }
        let candidate = Candidate {
            principal: &self.principal,
            scope: self.scope,
            preview: self.preview,
        };
        let admitted = match self
            .service
            .resolver
            .resolve_retrying(&entry.audience, &[candidate])
            .await
        {
            Ok(resolution) => resolution.admitted.first().copied().unwrap_or(false),
            Err(error) => {
                // As at fan-out: never continue past an event the stream may
                // have missed. It closes as lagged, before this event, so a
                // resuming client replays it.
                tracing::error!(error = ?error, stream.id = self.id, "failed to resolve access during replay; closing the stream");
                return Err(Stop::Closed(CloseReason::Lagged));
            }
        };
        Ok(admitted.then(|| Delivery {
            seq: entry.seq,
            event: entry.event.clone(),
            trace,
        }))
    }

    /// Send an event, or hold it for its coalescing window.
    async fn offer(
        &mut self,
        delivery: Delivery,
        closed: &mut oneshot::Receiver<CloseReason>,
    ) -> Result<(), Stop> {
        if self.preview && COALESCED_EVENTS.contains(&delivery.event.event_name.as_str()) {
            let key = (
                delivery.event.event_name.clone(),
                delivery.event.entity_id.clone(),
            );
            let now = tokio::time::Instant::now();
            if let Some(coalescing) = self.coalescing.get_mut(&key)
                && coalescing.window_ends > now
            {
                coalescing.pending = Some(delivery);
                return Ok(());
            }
            self.coalescing.insert(
                key,
                Coalescing {
                    window_ends: now + COALESCE_WINDOW,
                    pending: None,
                },
            );
        }
        self.send(delivery, closed).await
    }

    /// Send the latest event of every window that ended.
    async fn flush_windows(
        &mut self,
        closed: &mut oneshot::Receiver<CloseReason>,
    ) -> Result<(), Stop> {
        let now = tokio::time::Instant::now();
        let mut due = Vec::new();
        self.coalescing.retain(|_, coalescing| {
            if coalescing.window_ends > now {
                return true;
            }
            if let Some(pending) = coalescing.pending.take() {
                due.push(pending);
            }
            false
        });
        due.sort_by_key(|delivery| delivery.seq);
        for delivery in due {
            self.send(delivery, closed).await?;
        }
        Ok(())
    }

    async fn send(
        &mut self,
        delivery: Delivery,
        closed: &mut oneshot::Receiver<CloseReason>,
    ) -> Result<(), Stop> {
        let id = delivery.event.event_id.clone();
        let traceparent = match &delivery.trace {
            Some(parent) if self.traced => delivery_traceparent(&delivery.event, parent),
            _ => None,
        };
        let item = StreamItem::Event {
            event: delivery.event,
            traceparent,
        };
        self.transmit(item, closed).await?;
        self.last_sent = Some(id);
        self.delivered += 1;
        Ok(())
    }

    /// Hand one item to the transport, unless the stream closes first.
    async fn transmit(
        &mut self,
        item: StreamItem,
        closed: &mut oneshot::Receiver<CloseReason>,
    ) -> Result<(), Stop> {
        tokio::select! {
            biased;
            reason = &mut *closed => Err(Stop::Closed(reason.unwrap_or(CloseReason::Shutdown))),
            sent = self.transport.send(item) => sent.map_err(|_| Stop::Closed(CloseReason::Client)),
        }
    }

    async fn revalidate(&mut self) -> Result<(), Stop> {
        // Bounded, so a hung check never stops the stream draining its
        // buffer; a timeout is treated like a failed check.
        match tokio::time::timeout(CHECK_TIMEOUT, self.credential.still_valid()).await {
            Ok(Ok(true)) => {}
            Ok(Ok(false)) => return Err(Stop::Closed(CloseReason::Revoked)),
            Ok(Err(error)) => {
                tracing::warn!(error = ?error, stream.id = self.id, "failed to re-validate a stream's credential; keeping it open");
            }
            Err(_) => {
                tracing::warn!(
                    stream.id = self.id,
                    "re-validating a stream's credential timed out; keeping it open"
                );
            }
        }
        let renewal = tokio::time::timeout(
            CHECK_TIMEOUT,
            self.service
                .limiter
                .renew(&self.limit_keys, &self.lease_holder),
        )
        .await;
        match renewal {
            Ok(Ok(refused)) => {
                for key in refused {
                    tracing::warn!(
                        limit = key.kind(),
                        stream.id = self.id,
                        "a stream lost its concurrency lease; keeping it open"
                    );
                }
            }
            Ok(Err(error)) => {
                tracing::warn!(error = ?error, stream.id = self.id, "failed to renew a stream's concurrency lease");
            }
            Err(_) => {
                tracing::warn!(
                    stream.id = self.id,
                    "renewing a stream's concurrency lease timed out"
                );
            }
        }
        Ok(())
    }

    async fn finish(self, reason: CloseReason) {
        self.service.registry.deregister(self.id);
        crate::metrics::record_close(reason.as_str());
        self.service
            .limiter
            .release(&self.limit_keys, &self.lease_holder)
            .await;

        let control = match reason {
            CloseReason::Client | CloseReason::Shutdown => None,
            CloseReason::Lagged => Some(ControlEvent::Lagged {
                last_event_id: self.last_sent.clone(),
            }),
            CloseReason::Revoked => Some(ControlEvent::Revoked {
                reason: "credential",
            }),
            CloseReason::BotDeleted => Some(ControlEvent::Revoked {
                reason: "bot_deleted",
            }),
        };
        if let Some(control) = control {
            // Best effort: a client too slow to drain its buffer may not get
            // it, and reconnects on the closed connection either way.
            let _ = self.transport.try_send(StreamItem::Control(control));
        }

        let span = tracing::info_span!(
            "events.stream.close",
            stream.id = self.id,
            principal.kind = self.principal.kind.as_str(),
            credential.id = %self.principal.credential_id,
            close.reason = reason.as_str(),
            delivered = self.delivered,
            duration_ms = u64::try_from(self.opened.elapsed().as_millis()).unwrap_or(u64::MAX),
        );
        span.in_scope(|| tracing::info!("event stream closed"));
    }
}

/// Whether a context carries a span to continue: a record consumed without a
/// trace has none, and its delivery gets no `traceparent`.
pub(crate) fn has_span(context: &opentelemetry::Context) -> bool {
    use opentelemetry::trace::TraceContextExt as _;
    context.span().span_context().is_valid()
}

/// Opens this delivery's `webhook.stream.deliver` span as a child of the
/// context it was fanned out under and returns the span's W3C
/// `traceparent`: the inject-on-send half of the stream hop. `None` when no
/// tracer records it.
fn delivery_traceparent(
    event: &crate::domain::models::NormalizedEvent,
    parent: &opentelemetry::Context,
) -> Option<String> {
    use opentelemetry::trace::TraceContextExt as _;

    let span = tracing::info_span!(
        "webhook.stream.deliver",
        otel.kind = "producer",
        macro.event.id = %event.event_id,
        macro.event.type = %event.event_name,
        macro.entity.id = %event.entity_id,
    );
    // Before the span is entered or read, or it keeps an empty parent.
    let _ = span.set_parent(parent.clone());
    let context = span.context();
    if !context.span().span_context().is_valid() {
        return None;
    }
    let mut carrier = HashMap::new();
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.inject_context(&context, &mut carrier);
    });
    carrier.remove("traceparent")
}

async fn sleep_until(deadline: Option<tokio::time::Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

fn now_ms() -> u64 {
    u64::try_from(chrono::Utc::now().timestamp_millis()).unwrap_or_default()
}
