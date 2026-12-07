//! `POST /connectors/events`: the connector service's signed events.
//!
//! The service posts each connection event here, signed with a shared
//! secret (HMAC-SHA256 over `"{event_id}.{sequence}.{timestamp}.{body}"`,
//! `connector_client::events::verify_delivery`). The signature, checked in
//! constant time within five minutes of the signing time, is the route's
//! only gate: it is mounted outside user authentication, on cognition's
//! public origin. Each event applies once by its signed
//! `connector-event-id`, and only if its signed `connector-event-sequence`
//! is above that of every event of its connection applied before; the
//! service retries anything but a 2xx, and a repeat or an older event
//! answers 2xx without changing anything.
//! A change that connects or removes an app runs the host's hooks, as the
//! `/connectors` routes do.

use crate::{ConnectorHook, fire};
use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    routing::post,
};
use connector_client::events::{
    Delivery, EVENT_ID_HEADER, SEQUENCE_HEADER, SIGNATURE_HEADER, TIMESTAMP_HEADER, VerifyError,
    verify_delivery,
};
use connector_core::model::{Event, Secret, Status};
use connectors_core::service_events::{EventEffect, ServiceEvent, ServiceEvents};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(test)]
mod test;

/// The route's path. The connector service's `ConnectorEventsUrl` names it.
pub const EVENTS_PATH: &str = "/connectors/events";

/// The largest delivery the route reads. An event is a few hundred bytes;
/// the route is unauthenticated until its signature is checked, so a
/// larger body is refused (413) before anything is buffered past this,
/// whatever limit the host sets for its other routes.
pub const MAX_EVENT_BYTES: usize = 64 * 1024;

/// What the events route runs on.
#[derive(Clone)]
pub struct ConnectorEventsState {
    secret: Arc<Secret>,
    events: Arc<dyn ServiceEvents>,
    on_connected: Option<ConnectorHook>,
    on_removed: Option<ConnectorHook>,
}

impl ConnectorEventsState {
    /// Events signed with `secret`, applied by `events`.
    pub fn new(secret: String, events: Arc<dyn ServiceEvents>) -> Self {
        Self {
            secret: Arc::new(Secret(secret)),
            events,
            on_connected: None,
            on_removed: None,
        }
    }

    /// Run `hook` for each app an event connects.
    pub fn with_connected_hook(mut self, hook: ConnectorHook) -> Self {
        self.on_connected = Some(hook);
        self
    }

    /// Run `hook` for each app an event removes the last connection to.
    pub fn with_removed_hook(mut self, hook: ConnectorHook) -> Self {
        self.on_removed = Some(hook);
        self
    }
}

/// `POST /connectors/events`. Mount outside authentication.
pub fn connector_events_router<Global>(state: ConnectorEventsState) -> Router<Global>
where
    Global: Send + Sync,
{
    Router::new()
        .route(
            EVENTS_PATH,
            post(receive).layer(DefaultBodyLimit::max(MAX_EVENT_BYTES)),
        )
        .with_state(state)
}

/// The service's event as the domain sees it.
fn service_event(event: Event) -> ServiceEvent {
    let working = |status: Status| status == Status::Active;
    match event {
        Event::Connected(connection) => ServiceEvent::Connected {
            user: connection.user,
            connection_id: connection.id.0,
            provider_id: connection.provider.0,
            account_label: connection.account.label,
            working: working(connection.status),
        },
        Event::StatusChanged {
            user,
            connection,
            status,
        } => ServiceEvent::StatusChanged {
            user,
            connection_id: connection.0,
            working: working(status),
        },
        Event::Disconnected {
            user, connection, ..
        } => ServiceEvent::Disconnected {
            user,
            connection_id: connection.0,
        },
    }
}

/// The value of header `name`, as text.
fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Check, apply and react to one delivery. A refused delivery answers 401
/// (bad or stale signature) or 400 (not an event); a failure to apply
/// answers 500, so the service retries.
#[tracing::instrument(
    name = "connectors.service_event",
    skip_all,
    fields(
        event_id = tracing::field::Empty,
        sequence = tracing::field::Empty,
        outcome = tracing::field::Empty
    )
)]
async fn receive(
    State(state): State<ConnectorEventsState>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    let span = tracing::Span::current();
    let (Some(event_id), Some(sequence), Some(timestamp), Some(signature)) = (
        header(&headers, EVENT_ID_HEADER),
        header(&headers, SEQUENCE_HEADER),
        header(&headers, TIMESTAMP_HEADER),
        header(&headers, SIGNATURE_HEADER),
    ) else {
        span.record("outcome", "unsigned");
        return StatusCode::UNAUTHORIZED;
    };
    span.record("event_id", event_id);

    let delivery = Delivery {
        event_id,
        sequence,
        timestamp,
        signature,
        body: &body,
    };
    let verified = match verify_delivery(&state.secret, &delivery, now()) {
        Ok(verified) => verified,
        Err(error) => {
            let (outcome, status) = match error {
                VerifyError::Body => ("not_an_event", StatusCode::BAD_REQUEST),
                VerifyError::Timestamp => ("bad_timestamp", StatusCode::UNAUTHORIZED),
                VerifyError::Stale => ("stale", StatusCode::UNAUTHORIZED),
                VerifyError::Signature => ("bad_signature", StatusCode::UNAUTHORIZED),
            };
            span.record("outcome", outcome);
            tracing::warn!(outcome, "refused a connector service event");
            return status;
        }
    };

    span.record("sequence", verified.sequence);

    let effect = match state
        .events
        .apply(
            &verified.event_id,
            verified.sequence,
            service_event(verified.event),
        )
        .await
    {
        Ok(effect) => effect,
        Err(error) => {
            span.record("outcome", "failed");
            tracing::error!(error = ?error, "could not apply a connector service event");
            return StatusCode::INTERNAL_SERVER_ERROR;
        }
    };
    match effect {
        EventEffect::Connected { user, key } => {
            span.record("outcome", "connected");
            fire(
                state.on_connected.as_ref(),
                &user,
                std::slice::from_ref(&key),
            )
            .await;
        }
        EventEffect::Removed { user, key } => {
            span.record("outcome", "removed");
            fire(state.on_removed.as_ref(), &user, std::slice::from_ref(&key)).await;
        }
        EventEffect::Quiet => {
            span.record("outcome", "applied");
        }
        EventEffect::Repeated => {
            span.record("outcome", "repeated");
        }
        EventEffect::Superseded => {
            span.record("outcome", "superseded");
        }
    }
    StatusCode::NO_CONTENT
}
