//! `Events` as signed webhooks to Macro, through a Postgres outbox.
//!
//! [`PgEvents::publish`] only writes the event to the `event_outbox` table, in
//! the publishing request. [`WebhookDelivery::deliver_due`], called by the
//! binary's scheduler each round, POSTs due rows to Macro's webhook URL,
//! signed with HMAC-SHA256, and retries failures with backoff (30 s doubling
//! to 1 h, 15 attempts), at least once and in order per connection.
//!
//! The URL (`service_urls::ConnectorEventsUrl`) is cognition's public
//! `POST /connectors/events` (locally
//! `http://localhost:8101/cognition/connectors/events`); the signature is its
//! only gate. While it doesn't answer, every delivery fails and the outbox
//! holds the events undelivered. That is bounded, never silent: each row is
//! retried with the backoff above, and after `MAX_ATTEMPTS` (15) failures it
//! is marked `gave_up_at` with its `last_error` and logged at error ("gave up
//! delivering an event"). Rows are never deleted, so given-up events can be
//! replayed.
//!
//! The scheme, for Macro's receiver: the `POST` body is the `model::Event`
//! serde JSON. Headers: `connector-event-id` (a UUID, the same on retries:
//! dedupe on it), `connector-event-sequence` (the outbox row's sequence:
//! larger for each later event of a connection, so a receiver can ignore
//! an older event arriving after a newer one), `connector-timestamp` (Unix
//! seconds at send), and `connector-signature: v2=<hex>`, the lowercase hex
//! HMAC-SHA256(secret, "{event_id}.{sequence}.{timestamp}.{body}") over the
//! raw body bytes. The ID and sequence are signed so a captured delivery
//! can't be replayed under a fresh ID (or a later sequence). Verify in
//! constant time and refuse stale timestamps (`connector_client::events`
//! does). Any 2xx counts as delivered. [`signature`] computes it.
#![deny(missing_docs)]
#![expect(
    clippy::disallowed_methods,
    reason = "runtime queries: the connector database isn't macrodb, so the workspace's \
              offline query cache can't check them; the tests run each one"
)]

mod delivery;

pub use delivery::WebhookDelivery;

use std::sync::Arc;

use async_trait::async_trait;
use connector_core::model::{ConnectionId, Error, Event, Result, Secret};
use connector_core::ports::outbound::{Clock, Events};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use sqlx::PgPool;

use crate::postgres::log_db_error;

/// Header with the signature: `v2=` and the lowercase hex HMAC-SHA256.
pub const SIGNATURE_HEADER: &str = "connector-signature";
/// Header with the Unix time (seconds) the delivery was signed at.
pub const TIMESTAMP_HEADER: &str = "connector-timestamp";
/// Header with the event's ID: the same on every retry, for deduplication.
pub const EVENT_ID_HEADER: &str = "connector-event-id";
/// Header with the event's sequence: larger for each later event of the
/// same connection (and across connections, without meaning there).
pub const SEQUENCE_HEADER: &str = "connector-event-sequence";
/// The signature's version prefix.
pub const SIGNATURE_VERSION: &str = "v2";

/// The `connector-signature` value for event `event_id` with `sequence` and
/// `body`, sent at `timestamp`: `v2=` + hex(HMAC-SHA256(secret,
/// "{event_id}.{sequence}.{timestamp}.{body}")). (HMAC takes a key of any
/// length, so the error never happens in practice.)
pub fn signature(
    secret: &Secret,
    event_id: &str,
    sequence: u64,
    timestamp: u64,
    body: &[u8],
) -> Result<String> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret.0.as_bytes())
        .map_err(|_| Error::Invalid("webhook secret isn't a valid HMAC key".into()))?;
    mac.update(event_id.as_bytes());
    mac.update(b".");
    mac.update(sequence.to_string().as_bytes());
    mac.update(b".");
    mac.update(timestamp.to_string().as_bytes());
    mac.update(b".");
    mac.update(body);
    Ok(format!(
        "{SIGNATURE_VERSION}={}",
        hex::encode(mac.finalize().into_bytes())
    ))
}

/// The event's kind and connection, for the outbox row and spans.
fn describe(event: &Event) -> (&'static str, &ConnectionId) {
    match event {
        Event::Connected(c) => ("connected", &c.id),
        Event::StatusChanged { connection, .. } => ("status_changed", connection),
        Event::Disconnected { connection, .. } => ("disconnected", connection),
    }
}

/// Publishes events to the outbox; [`WebhookDelivery`] sends them.
#[derive(Clone)]
pub struct PgEvents {
    pool: PgPool,
    clock: Arc<dyn Clock>,
}

impl PgEvents {
    /// Events on the connector database (migrated with
    /// [`crate::postgres::MIGRATOR`]).
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>) -> Self {
        Self { pool, clock }
    }
}

#[async_trait]
impl Events for PgEvents {
    #[tracing::instrument(
        name = "connector.events.publish",
        skip_all,
        fields(kind = describe(&event).0, connection_id = %describe(&event).1 .0, event_id = tracing::field::Empty)
    )]
    async fn publish(&self, event: Event) {
        const OP: &str = "events.publish";
        let (kind, connection) = describe(&event);
        let body = match serde_json::to_string(&event) {
            Ok(body) => body,
            Err(_) => {
                tracing::error!(op = OP, kind = "serialize", "event dropped");
                return;
            }
        };
        let id = macro_uuid::generate_uuid_v7();
        tracing::Span::current().record("event_id", tracing::field::display(id));
        let mut trace = http::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut trace);
        let header = |name: &str| {
            trace
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        let Ok(now) = i64::try_from(self.clock.now()) else {
            tracing::error!(op = OP, kind = "time_out_of_range", "event dropped");
            return;
        };
        // The port can't fail the change that caused the event, so a failed
        // write is logged and the event is lost; the row is written in the
        // publishing request, so this only happens when the database is down.
        let _ = sqlx::query(
            "INSERT INTO event_outbox \
               (id, connection_id, kind, body, trace_parent, trace_state, created_at, \
                next_attempt_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $7)",
        )
        .bind(id)
        .bind(&connection.0)
        .bind(kind)
        .bind(&body)
        .bind(header("traceparent"))
        .bind(header("tracestate"))
        .bind(now)
        .execute(&self.pool)
        .await
        .inspect_err(|e| log_db_error(OP, e));
    }
}

#[cfg(test)]
mod test;
