//! Sending the outbox to Macro's webhook.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use connector_core::model::{Error, Result, Secret};
use connector_core::ports::outbound::Clock;
use futures::StreamExt;
use macro_uuid::Uuid;
use sqlx::PgPool;
use tracing::Instrument;
use url::Url;

use super::{EVENT_ID_HEADER, SEQUENCE_HEADER, SIGNATURE_HEADER, TIMESTAMP_HEADER, signature};
use crate::postgres::{db_error, log_db_error};

/// Per-request timeout for a webhook POST.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a claimed row stays out of other rounds while it is being sent.
/// Longer than a round can take, so a row is only re-sent early if the
/// instance sending it died.
const LEASE_SECS: i64 = 300;
/// The first retry's delay; each later one doubles, up to [`MAX_BACKOFF_SECS`].
const FIRST_BACKOFF_SECS: i64 = 30;
/// The longest delay between retries.
const MAX_BACKOFF_SECS: i64 = 3600;
/// Attempts before a row is given up on (about nine hours of retrying).
pub(super) const MAX_ATTEMPTS: i32 = 15;
/// POSTs in flight at once within a round.
const CONCURRENCY: usize = 8;

/// The delay before the retry after attempt number `attempts` failed.
fn backoff_secs(attempts: i32) -> i64 {
    let doublings = u32::try_from(attempts.saturating_sub(1))
        .unwrap_or(0)
        .min(20);
    FIRST_BACKOFF_SECS
        .saturating_mul(1_i64 << doublings)
        .min(MAX_BACKOFF_SECS)
}

/// Sends due outbox rows to Macro's webhook, signed, at least once each, and
/// in order per connection: a row waits while an earlier one for the same
/// connection is undelivered (until that one is delivered or given up on).
#[derive(Clone)]
pub struct WebhookDelivery {
    pool: PgPool,
    clock: Arc<dyn Clock>,
    client: reqwest::Client,
    url: Url,
    secret: Secret,
}

#[derive(sqlx::FromRow)]
struct Claimed {
    id: Uuid,
    seq: i64,
    connection_id: String,
    kind: String,
    body: String,
    attempts: i32,
    trace_parent: Option<String>,
    trace_state: Option<String>,
}

/// How one POST went.
enum Sent {
    Delivered,
    /// A fixed description (a status code or an error kind), never a body.
    Failed(String),
}

impl WebhookDelivery {
    /// Delivery to `url` (Macro's own events endpoint, not a user's app),
    /// signed with `secret`. Redirects aren't followed.
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>, url: Url, secret: Secret) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| {
                tracing::error!(kind = "http_client", "building the webhook client failed");
                Error::Unavailable
            })?;
        Ok(Self {
            pool,
            clock,
            client,
            url,
            secret,
        })
    }

    /// Send up to `limit` due rows; returns how many were delivered. Rows
    /// that fail are retried in a later round, after a backoff.
    pub fn deliver_due(&self, limit: usize) -> impl Future<Output = Result<usize>> + Send + '_ {
        self.deliver_due_inner(limit)
    }

    #[tracing::instrument(
        name = "connector.events.deliver_due",
        skip_all,
        fields(
            limit,
            claimed = tracing::field::Empty,
            delivered = tracing::field::Empty,
            failed = tracing::field::Empty,
        ),
        err
    )]
    async fn deliver_due_inner(&self, limit: usize) -> Result<usize> {
        const OP: &str = "events.deliver_due";
        let now = crate::postgres::to_db_secs(self.clock.now())?;
        // Claim: due, undelivered rows with no earlier undelivered row for
        // their connection, locked so concurrent rounds on other instances
        // skip them, and leased so they're skipped until this round settles.
        let mut claimed: Vec<Claimed> = sqlx::query_as(
            "UPDATE event_outbox o \
             SET attempts = o.attempts + 1, next_attempt_at = $2 \
             WHERE o.id IN ( \
               SELECT d.id FROM event_outbox d \
               WHERE d.delivered_at IS NULL AND d.gave_up_at IS NULL \
                 AND d.next_attempt_at <= $1 \
                 AND NOT EXISTS ( \
                   SELECT 1 FROM event_outbox e \
                   WHERE e.connection_id = d.connection_id AND e.seq < d.seq \
                     AND e.delivered_at IS NULL AND e.gave_up_at IS NULL) \
               ORDER BY d.seq \
               LIMIT $3 \
               FOR UPDATE SKIP LOCKED) \
             RETURNING o.id, o.seq, o.connection_id, o.kind, o.body, o.attempts, \
               o.trace_parent, o.trace_state",
        )
        .bind(now)
        .bind(now.saturating_add(LEASE_SECS))
        .bind(crate::postgres::db_limit(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| db_error(OP, e))?;
        claimed.sort_by_key(|c| c.seq);
        let span = tracing::Span::current();
        span.record("claimed", claimed.len());

        let outcomes: Vec<(Claimed, Sent)> = futures::stream::iter(claimed)
            .map(|row| async move {
                let sent = self.send(&row).await;
                (row, sent)
            })
            .buffer_unordered(CONCURRENCY)
            .collect()
            .await;

        let (mut delivered, mut failed) = (0, 0);
        for (row, sent) in outcomes {
            let settled = match sent {
                Sent::Delivered => {
                    delivered += 1;
                    self.settle_delivered(&row).await
                }
                Sent::Failed(why) => {
                    failed += 1;
                    self.settle_failed(&row, &why).await
                }
            };
            // A row that can't be settled is retried once its lease ends.
            let _ = settled.inspect_err(|e| log_db_error("events.settle", e));
        }
        span.record("delivered", delivered);
        span.record("failed", failed);
        Ok(delivered)
    }

    /// POST one row. Its span joins the trace of the change that published it.
    async fn send(&self, row: &Claimed) -> Sent {
        let span = tracing::debug_span!(
            "connector.events.deliver",
            event_id = %row.id,
            connection_id = %row.connection_id,
            kind = %row.kind,
            attempt = row.attempts,
            http.status = tracing::field::Empty,
            error_kind = tracing::field::Empty,
        );
        let mut parent = http::HeaderMap::new();
        for (name, value) in [
            ("traceparent", &row.trace_parent),
            ("tracestate", &row.trace_state),
        ] {
            if let Some(v) = value.as_deref().and_then(|v| v.parse().ok()) {
                parent.insert(name, v);
            }
        }
        macro_tower_layers::adopt_remote_parent(&span, &parent);
        self.post(row).instrument(span).await
    }

    async fn post(&self, row: &Claimed) -> Sent {
        let span = tracing::Span::current();
        let timestamp = self.clock.now();
        let id = row.id.to_string();
        // The identity column starts at 1; a negative one would be corrupt.
        let Ok(sequence) = u64::try_from(row.seq) else {
            return Sent::Failed("sequence".into());
        };
        let signed = match signature(&self.secret, &id, sequence, timestamp, row.body.as_bytes()) {
            Ok(s) => s,
            Err(_) => return Sent::Failed("signing".into()),
        };
        let mut headers = http::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let result = self
            .client
            .post(self.url.clone())
            .headers(headers)
            .header(http::header::CONTENT_TYPE, "application/json")
            .header(EVENT_ID_HEADER, id)
            .header(SEQUENCE_HEADER, sequence.to_string())
            .header(TIMESTAMP_HEADER, timestamp.to_string())
            .header(SIGNATURE_HEADER, signed)
            .body(row.body.clone())
            .send()
            .await;
        let failed = |kind: String| {
            span.record("error_kind", kind.as_str());
            Sent::Failed(kind)
        };
        match result {
            Ok(response) => {
                let status = response.status();
                span.record("http.status", status.as_u16());
                if status.is_success() {
                    Sent::Delivered
                } else {
                    failed(format!("status {}", status.as_u16()))
                }
            }
            Err(e) if e.is_timeout() => failed("timeout".into()),
            Err(e) if e.is_connect() => failed("connect".into()),
            Err(_) => failed("request".into()),
        }
    }

    async fn settle_delivered(&self, row: &Claimed) -> std::result::Result<(), sqlx::Error> {
        let now = crate::postgres::bound_secs(self.clock.now());
        sqlx::query("UPDATE event_outbox SET delivered_at = $2, last_error = NULL WHERE id = $1")
            .bind(row.id)
            .bind(now)
            .execute(&self.pool)
            .await
            .map(drop)
    }

    async fn settle_failed(
        &self,
        row: &Claimed,
        why: &str,
    ) -> std::result::Result<(), sqlx::Error> {
        let now = crate::postgres::bound_secs(self.clock.now());
        if row.attempts >= MAX_ATTEMPTS {
            tracing::error!(
                event_id = %row.id,
                connection_id = %row.connection_id,
                attempts = row.attempts,
                last_error = why,
                "gave up delivering an event"
            );
            return sqlx::query(
                "UPDATE event_outbox SET gave_up_at = $2, last_error = $3 WHERE id = $1",
            )
            .bind(row.id)
            .bind(now)
            .bind(why)
            .execute(&self.pool)
            .await
            .map(drop);
        }
        sqlx::query("UPDATE event_outbox SET next_attempt_at = $2, last_error = $3 WHERE id = $1")
            .bind(row.id)
            .bind(now.saturating_add(backoff_secs(row.attempts)))
            .bind(why)
            .execute(&self.pool)
            .await
            .map(drop)
    }
}
