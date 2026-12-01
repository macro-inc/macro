//! The mail provider's `message.received` webhook, mounted at
//! [`WEBHOOK_PATH`]: verified against the signing secret and its 5-minute
//! replay window, then handed to the arrivals use case as a hint. No Macro
//! credential: the signature is the only authentication, and nothing in the
//! body is trusted beyond which mailbox and message to read back.

#[cfg(test)]
mod test;

use std::sync::Arc;

use axum::{
    Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
};
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::domain::arrivals::MailArrivalUseCases;
use crate::domain::models::{AgentMailboxError, MailNotice, ProviderMailboxId, ProviderMessageId};

/// Where email_service serves the webhook, below its `/email` routes; the
/// public URL is `EmailServiceUrl` followed by this path.
pub const WEBHOOK_PATH: &str = "/email/agent-mailbox/webhooks/deadsimple";

/// Header carrying the delivery's Unix timestamp, in seconds.
pub const TIMESTAMP_HEADER: &str = "x-dse-webhook-timestamp";
/// Header carrying `sha256=<hex>`: HMAC-SHA256 over `"<timestamp>.<body>"`.
pub const SIGNATURE_HEADER: &str = "x-dse-webhook-signature";
/// How far a delivery's timestamp may be from now, either way.
pub const REPLAY_WINDOW_SECONDS: i64 = 300;

/// The event this route acts on; every other one is acknowledged and dropped.
const MESSAGE_RECEIVED: &str = "message.received";

/// The webhook's signing secret. Redacts `Debug`.
#[derive(Clone)]
pub struct WebhookSecret(String);

impl WebhookSecret {
    /// Wrap the configured secret.
    #[must_use]
    pub fn new(value: String) -> Self {
        Self(value)
    }
}

impl std::fmt::Debug for WebhookSecret {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("WebhookSecret(redacted)")
    }
}

/// Router state.
pub struct WebhookState<Arrivals> {
    /// The arrivals use cases.
    pub arrivals: Arc<Arrivals>,
    /// The signing secret.
    pub secret: WebhookSecret,
}

impl<Arrivals> Clone for WebhookState<Arrivals> {
    fn clone(&self) -> Self {
        Self {
            arrivals: self.arrivals.clone(),
            secret: self.secret.clone(),
        }
    }
}

/// Why a delivery was refused before anything read it.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A header is missing or malformed.
    Malformed,
    /// The timestamp is outside the replay window.
    Stale,
    /// The signature does not match.
    BadSignature,
}

/// Check a delivery's signature and timestamp against `secret` at `now`.
pub fn verify(
    secret: &WebhookSecret,
    headers: &HeaderMap,
    body: &[u8],
    now: DateTime<Utc>,
) -> Result<(), Refusal> {
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
    let timestamp = header(TIMESTAMP_HEADER).ok_or(Refusal::Malformed)?;
    let signature = header(SIGNATURE_HEADER)
        .and_then(|value| value.strip_prefix("sha256="))
        .and_then(|value| hex::decode(value).ok())
        .ok_or(Refusal::Malformed)?;
    let seconds: i64 = timestamp.parse().map_err(|_| Refusal::Malformed)?;
    if now.timestamp().abs_diff(seconds) > REPLAY_WINDOW_SECONDS.unsigned_abs() {
        return Err(Refusal::Stale);
    }

    // An empty secret would accept anyone's signature: refuse instead.
    if secret.0.is_empty() {
        return Err(Refusal::BadSignature);
    }
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.0.as_bytes()).map_err(|_| Refusal::BadSignature)?;
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(body);
    mac.verify_slice(&signature)
        .map_err(|_| Refusal::BadSignature)
}

/// The mailbox and message a `message.received` delivery names, or `None`
/// for any other event. The provider's documented shapes differ (`message` or
/// `data`), so both are read; nothing else in the body is used.
pub fn notice(body: &serde_json::Value) -> Option<MailNotice> {
    if body.get("event").and_then(serde_json::Value::as_str) != Some(MESSAGE_RECEIVED) {
        return None;
    }
    let inner = body.get("message").or_else(|| body.get("data"));
    let field = |name: &str| {
        body.get(name)
            .or_else(|| inner.and_then(|inner| inner.get(name)))
            .and_then(serde_json::Value::as_str)
    };
    let mailbox = field("inbox_id")?;
    let message = field("message_id")?;
    let message = ProviderMessageId::parse(message).ok()?;
    Some(MailNotice {
        mailbox: ProviderMailboxId(mailbox.to_owned()),
        message,
    })
}

/// The webhook route: `POST /` (nest it at [`WEBHOOK_PATH`]).
pub fn webhook_router<Arrivals, State2>(state: WebhookState<Arrivals>) -> Router<State2>
where
    Arrivals: MailArrivalUseCases,
    State2: Send + Sync + 'static,
{
    Router::new()
        .route("/", post(receive::<Arrivals>))
        .with_state(state)
}

/// One delivery. `204` once handled (recorded, a duplicate, an unknown
/// mailbox, another event), `401` when refused, `503` when the provider
/// can't be read so it redelivers later, `500` when Macro failed.
#[tracing::instrument(name = "agent_mailbox.webhook", skip_all, fields(refusal))]
async fn receive<Arrivals: MailArrivalUseCases>(
    State(state): State<WebhookState<Arrivals>>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    if let Err(refusal) = verify(&state.secret, &headers, &body, Utc::now()) {
        tracing::Span::current().record("refusal", tracing::field::debug(&refusal));
        tracing::warn!(refusal = ?refusal, "refused a mail provider webhook delivery");
        return StatusCode::UNAUTHORIZED;
    }
    let Ok(body) = serde_json::from_slice::<serde_json::Value>(&body) else {
        return StatusCode::BAD_REQUEST;
    };
    let Some(notice) = notice(&body) else {
        return StatusCode::NO_CONTENT;
    };

    match state
        .arrivals
        .mail_arrived(notice, crate::trace_context::current())
        .await
    {
        Ok(_) => StatusCode::NO_CONTENT,
        Err(AgentMailboxError::Unavailable) => StatusCode::SERVICE_UNAVAILABLE,
        Err(error) => {
            // Display only: a database error's detail can name the agent.
            tracing::error!(error = %error, "could not record received mail");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}
