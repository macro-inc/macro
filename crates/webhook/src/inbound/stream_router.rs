//! Axum SSE router for live webhook event streaming.
//!
//! `GET /webhook/events/stream` holds a Server-Sent Events response open and
//! delivers every broker event that matches the caller's filters and passes
//! the caller's entity access. Each SSE event's `id` is the UUIDv7 broker
//! event id and its `event` is the event name; the `data` is the same broker
//! envelope persisted webhooks deliver. For a subscriber that is an agent
//! teammate it adds a top-level W3C `traceparent` when the broker record
//! carried one, so the agent's answer continues the sender's trace. A client that asks to `resume` with the
//! standard SSE `Last-Event-ID` header first receives the events this process
//! still retains after that id (see [`StreamCursor`]); events older than the
//! retention are missed and must be resynced out of band when needed.
//!
//! The response's `x-macro-stream-heartbeat` header gives the interval at which
//! the stream sends `event: heartbeat` (data `{}`, no id) while this process's
//! broker consumer is making progress. A client that hears neither an event
//! nor a heartbeat for several intervals can reconnect and resume.
//!
//! Every stream opens with an `: open` comment, written at once, because the
//! gateway forwards the headers only with the first body bytes. The
//! `: keep-alive` comments only keep idle proxies from closing the connection;
//! they come from a timer here and say nothing about the event source. Like
//! `Last-Event-ID`, the header and the heartbeat event are left out of the
//! OpenAPI spec while macrod is their one client.
//!
//! `POST /webhook/events/stream` is the same stream with its scope and filters
//! in a JSON body instead of the URL, so filter ids (a user id is an email)
//! stay out of access logs, which record URLs. It too is left out of the
//! OpenAPI spec while the agent harness is its one client.

#[cfg(test)]
mod test;

use crate::domain::models::{
    STREAM_HEARTBEAT_EVENT, STREAM_HEARTBEAT_HEADER, STREAM_HEARTBEAT_INTERVAL, WebhookFilters,
    WebhookScope,
};
use crate::domain::stream::{
    StreamCursor, StreamItem, WebhookEventStreamService, WebhookStreamError,
};
use axum::{
    Json, Router,
    extract::{FromRef, Query, State},
    http::{HeaderMap, StatusCode},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::get,
};
use futures::{Stream, StreamExt as _};
use macro_authorization::{
    ActingUser, MacroAuthorizationExtractor, MacroAuthorizationService, MacroAuthorizationState,
};
use model_error_response::ErrorResponse;
use std::convert::Infallible;
use std::time::Duration;

/// Interval between SSE comment keep-alives.
///
/// Must stay well under every load balancer idle timeout on the path.
const KEEP_ALIVE_INTERVAL: Duration = Duration::from_secs(20);

/// The SSE comment every stream opens with, so its headers leave at once.
const OPENING_COMMENT: &str = "open";

/// State for the webhook event stream router.
pub struct WebhookStreamRouterState<St, Auth> {
    stream_service: St,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<St: Clone, Auth> Clone for WebhookStreamRouterState<St, Auth> {
    fn clone(&self) -> Self {
        Self {
            stream_service: self.stream_service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<St, Auth> WebhookStreamRouterState<St, Auth> {
    /// Create webhook event stream router state.
    pub fn new(stream_service: St, authorization_state: MacroAuthorizationState<Auth>) -> Self {
        Self {
            stream_service,
            authorization_state,
        }
    }
}

impl<St, Auth> FromRef<WebhookStreamRouterState<St, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &WebhookStreamRouterState<St, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// Create the webhook event stream router.
pub fn webhook_stream_router<St, Auth, T>(state: WebhookStreamRouterState<St, Auth>) -> Router<T>
where
    St: WebhookEventStreamService,
    Auth: MacroAuthorizationService,
    T: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/events/stream",
            get(stream_events::<St, Auth>).post(stream_events_from_body::<St, Auth>),
        )
        .with_state(state)
}

/// Query parameters selecting the events a stream delivers.
#[derive(Debug, serde::Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StreamEventsQuery {
    /// Personal or team workspace whose webhook lifecycle events are delivered.
    pub scope: WebhookScope,
    /// URL-encoded JSON array of webhook filters, identical to the persisted
    /// webhook `filters` field.
    pub filters: Option<String>,
}

/// The selection of [`StreamEventsQuery`] as a `POST` body.
#[derive(Debug, serde::Deserialize)]
pub struct StreamEventsBody {
    /// Personal or team workspace whose webhook lifecycle events are delivered.
    pub scope: WebhookScope,
    /// Webhook filters, identical to the persisted webhook `filters` field.
    pub filters: WebhookFilters,
}

/// Asks for the retained events after `Last-Event-ID` before live ones.
///
/// Kept out of the documented parameters: its clients opt in on their own
/// (macrod, and the SDK's `listen({ resume })`, which adds it to the URL).
/// Without it the stream is exactly what it was before resuming existed, so
/// a browser `EventSource` or another listener reconnecting never replays.
#[derive(Debug, serde::Deserialize)]
pub struct ResumeQuery {
    /// `true` replays the retained events after `Last-Event-ID` first. Kept
    /// as text so any other value means no, rather than refusing the
    /// client.
    #[serde(default)]
    pub resume: Option<String>,
}

/// Parse the query's filters into the typed filter model.
fn parse_filters(filters: Option<String>) -> Result<WebhookFilters, WebhookStreamHandlerError> {
    let bad_request =
        |message: String| WebhookStreamHandlerError(WebhookStreamError::BadRequest(message));

    let Some(filters) = filters else {
        return Err(bad_request("`filters` is required".to_string()));
    };
    serde_json::from_str(&filters)
        .map_err(|error| bad_request(format!("invalid `filters` JSON: {error}")))
}

/// The cursor a reconnecting client resumes from, sent the standard SSE way.
///
/// One this service cannot read is no cursor: the stream opens live, as it
/// did before resuming existed. Refusing it would stop a browser
/// `EventSource` from ever reconnecting.
fn resume_cursor(headers: &HeaderMap) -> Option<StreamCursor> {
    let value = headers.get(LAST_EVENT_ID_HEADER)?;
    let cursor = value
        .to_str()
        .ok()
        .and_then(|value| StreamCursor::parse(value).ok());
    if cursor.is_none() {
        tracing::info!("ignoring an unreadable Last-Event-ID; the stream opens live");
    }
    cursor
}

/// The SSE header a reconnecting client names its last seen event with.
const LAST_EVENT_ID_HEADER: &str = "last-event-id";

/// Stream matching broker events to the caller over Server-Sent Events.
#[utoipa::path(
    get,
    path = "/webhook/events/stream",
    params(StreamEventsQuery),
    responses(
        (status = 200, description = "Server-Sent Events stream of matching broker events", content_type = "text/event-stream", body = String),
        (status = 400, description = "Bad request", body = ErrorResponse),
        (status = 403, description = "Forbidden", body = ErrorResponse),
        (status = 500, description = "Internal server error", body = ErrorResponse),
    ),
    tag = "webhook"
)]
pub async fn stream_events<St: WebhookEventStreamService, Auth: MacroAuthorizationService>(
    State(state): State<WebhookStreamRouterState<St, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, ActingUser>,
    headers: HeaderMap,
    Query(query): Query<StreamEventsQuery>,
    Query(resume): Query<ResumeQuery>,
) -> Result<
    (
        [(&'static str, String); 1],
        Sse<impl Stream<Item = Result<Event, Infallible>> + Send + 'static>,
    ),
    WebhookStreamHandlerError,
> {
    let filters = parse_filters(query.filters)?;
    open_events(state, authorization, headers, query.scope, filters, resume).await
}

/// The same stream as [`stream_events`], selected by a JSON body.
pub async fn stream_events_from_body<
    St: WebhookEventStreamService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<WebhookStreamRouterState<St, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, ActingUser>,
    headers: HeaderMap,
    Query(resume): Query<ResumeQuery>,
    Json(body): Json<StreamEventsBody>,
) -> Result<
    (
        [(&'static str, String); 1],
        Sse<impl Stream<Item = Result<Event, Infallible>> + Send + 'static>,
    ),
    WebhookStreamHandlerError,
> {
    open_events(
        state,
        authorization,
        headers,
        body.scope,
        body.filters,
        resume,
    )
    .await
}

/// Open the caller's stream as Server-Sent Events.
async fn open_events<St: WebhookEventStreamService, Auth: MacroAuthorizationService>(
    state: WebhookStreamRouterState<St, Auth>,
    authorization: MacroAuthorizationExtractor<Auth, ActingUser>,
    headers: HeaderMap,
    scope: WebhookScope,
    filters: WebhookFilters,
    resume: ResumeQuery,
) -> Result<
    (
        [(&'static str, String); 1],
        Sse<impl Stream<Item = Result<Event, Infallible>> + Send + 'static>,
    ),
    WebhookStreamHandlerError,
> {
    let after = (resume.resume.as_deref() == Some("true"))
        .then(|| resume_cursor(&headers))
        .flatten();

    let events = state
        .stream_service
        .open_stream(
            authorization.authorization.user.macro_user_id,
            scope,
            filters,
            after,
        )
        .await?;

    let events = events.filter_map(|item| async move {
        let delivered = match item {
            StreamItem::Event(delivered) => delivered,
            StreamItem::Heartbeat => {
                // `{}`, not empty: SDK listeners JSON-parse every data line.
                return Some(Ok(Event::default().event(STREAM_HEARTBEAT_EVENT).data("{}")));
            }
        };
        let event = &delivered.candidate.event;
        let data = StreamEventData {
            envelope: &event.broker_envelope,
            traceparent: delivered.traceparent.as_deref(),
        };
        match Event::default()
            .id(&event.event_id)
            .event(&event.event_name)
            .json_data(&data)
        {
            Ok(sse_event) => Some(Ok(sse_event)),
            // A broker envelope is already-parsed JSON; failure here is a bug.
            Err(error) => {
                tracing::error!(error = ?error, event_id = %event.event_id, "failed to encode SSE event");
                None
            }
        }
    });

    // Written before any event: the gateway forwards a response's headers only
    // with its first body bytes, and a quiet stream's are otherwise its first
    // keep-alive, 20 s away, past macrod's deadline for the headers. SSE
    // clients ignore comments, so it moves no cursor and is no heartbeat.
    let events = futures::stream::once(async { Ok(Event::default().comment(OPENING_COMMENT)) })
        .chain(events);

    let heartbeat = [(
        STREAM_HEARTBEAT_HEADER,
        STREAM_HEARTBEAT_INTERVAL.as_secs().to_string(),
    )];
    Ok((
        heartbeat,
        Sse::new(events).keep_alive(
            KeepAlive::new()
                .interval(KEEP_ALIVE_INTERVAL)
                .text("keep-alive"),
        ),
    ))
}

/// One event's SSE `data`: the broker envelope persisted webhooks deliver,
/// plus, on the stream only and only for an agent teammate, the
/// `traceparent` of its delivery span (see `DeliveredEvent`).
///
/// A top-level JSON field rather than an SSE field: SSE carries only `id`,
/// `event`, `data` and `retry`, and clients that read the envelope ignore a
/// key they don't know.
#[derive(serde::Serialize)]
struct StreamEventData<'a> {
    // Always a JSON object, with no `traceparent` key of its own.
    #[serde(flatten)]
    envelope: &'a serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    traceparent: Option<&'a str>,
}

/// Webhook stream handler error.
pub struct WebhookStreamHandlerError(WebhookStreamError);

impl From<WebhookStreamError> for WebhookStreamHandlerError {
    fn from(error: WebhookStreamError) -> Self {
        Self(error)
    }
}

impl IntoResponse for WebhookStreamHandlerError {
    fn into_response(self) -> Response {
        let status = match self.0 {
            WebhookStreamError::BadRequest(_) => StatusCode::BAD_REQUEST,
            WebhookStreamError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let message = if status == StatusCode::INTERNAL_SERVER_ERROR {
            tracing::error!(error = ?self.0, "webhook stream handler error");
            "internal server error".to_string()
        } else {
            self.0.to_string()
        };
        (
            status,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response()
    }
}
