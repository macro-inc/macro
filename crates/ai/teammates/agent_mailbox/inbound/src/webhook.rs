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
use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Meter};
use sha2::Sha256;

use agent_mailbox_core::arrivals::MailArrivalUseCases;
use agent_mailbox_core::models::{
    AgentMailboxError, Arrival, MailNotice, ProviderMailboxId, ProviderMessageId,
};

/// Where email_service serves the webhook, below its `/email` routes; the
/// public URL is `EmailServiceUrl` followed by this path.
pub const WEBHOOK_PATH: &str = "/email/agent-mailbox/webhooks/deadsimple";

/// The webhook's public URL under `service_urls::EmailServiceUrl`, the environment's
/// `EmailServiceUrl`: where the provider delivers, and how email_service and
/// the register tool find its webhook.
#[must_use]
pub fn webhook_url(email_service_url: &str) -> String {
    format!("{}{WEBHOOK_PATH}", email_service_url.trim_end_matches('/'))
}

/// Header carrying the delivery's Unix timestamp, in seconds.
pub const TIMESTAMP_HEADER: &str = "x-dse-webhook-timestamp";
/// Header carrying `sha256=<hex>`: HMAC-SHA256 over `"<timestamp>.<body>"`.
pub const SIGNATURE_HEADER: &str = "x-dse-webhook-signature";
/// How far a delivery's timestamp may be from now, either way.
pub const REPLAY_WINDOW_SECONDS: i64 = 300;

/// The event this route acts on; every other one is acknowledged and dropped.
const MESSAGE_RECEIVED: &str = "message.received";

/// The meter the webhook counts on.
const METER_NAME: &str = "agent_mailbox";

/// Counter of webhook deliveries, by `outcome` ([`Delivery`]).
pub const DELIVERIES: &str = "agent_mailbox.webhook.deliveries";

/// How one delivery ended, as [`DELIVERIES`] counts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Delivery {
    /// Refused: unsigned, badly signed or stale (`401`).
    Refused,
    /// Signed, but not JSON, or a `message.received` that names no
    /// mailbox or no valid message (`400`).
    Malformed,
    /// Another event than `message.received`, acknowledged (`204`).
    OtherEvent,
    /// Handled by the arrivals use case (`204`), by how it ended.
    Arrived(Arrival),
    /// The provider could not be read; it redelivers (`503`).
    Unavailable,
    /// Macro failed (`500`).
    Failed,
}

impl Delivery {
    /// The counted outcome: an arrival by its own name.
    fn outcome(self) -> &'static str {
        match self {
            Self::Arrived(arrival) => arrival.into(),
            Self::Refused => "refused",
            Self::Malformed => "malformed",
            Self::OtherEvent => "other_event",
            Self::Unavailable => "unavailable",
            Self::Failed => "failed",
        }
    }
}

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
    arrivals: Arc<Arrivals>,
    secret: WebhookSecret,
    deliveries: Counter<u64>,
}

impl<Arrivals> WebhookState<Arrivals> {
    /// The arrivals use cases and the signing secret, counting deliveries
    /// ([`DELIVERIES`]) on the global meter provider.
    pub fn new(arrivals: Arc<Arrivals>, secret: WebhookSecret) -> Self {
        Self::with_meter(arrivals, secret, &opentelemetry::global::meter(METER_NAME))
    }

    /// Like [`Self::new`], counting deliveries on `meter`.
    pub fn with_meter(arrivals: Arc<Arrivals>, secret: WebhookSecret, meter: &Meter) -> Self {
        Self {
            arrivals,
            secret,
            deliveries: meter
                .u64_counter(DELIVERIES)
                .with_description("Mail provider webhook deliveries, by outcome")
                .build(),
        }
    }
}

impl<Arrivals> Clone for WebhookState<Arrivals> {
    fn clone(&self) -> Self {
        Self {
            arrivals: self.arrivals.clone(),
            secret: self.secret.clone(),
            deliveries: self.deliveries.clone(),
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

/// Why a `message.received` delivery names no mail Macro can read back.
#[derive(Debug, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum MalformedNotice {
    /// No `inbox_id`.
    MissingMailbox,
    /// No `message_id`.
    MissingMessage,
    /// A `message_id` that is not a provider message id.
    InvalidMessage,
}

/// The mailbox and message a `message.received` delivery names, `None` for
/// any other event, or why a `message.received` names none: that is refused,
/// never acknowledged, so the mail is not lost without a trace. The
/// provider's documented shapes differ (`message` or `data`), so both are
/// read; nothing else in the body is used.
pub fn notice(body: &serde_json::Value) -> Result<Option<MailNotice>, MalformedNotice> {
    if body.get("event").and_then(serde_json::Value::as_str) != Some(MESSAGE_RECEIVED) {
        return Ok(None);
    }
    let inner = body.get("message").or_else(|| body.get("data"));
    let field = |name: &str| {
        body.get(name)
            .or_else(|| inner.and_then(|inner| inner.get(name)))
            .and_then(serde_json::Value::as_str)
    };
    let mailbox = field("inbox_id").ok_or(MalformedNotice::MissingMailbox)?;
    let message = field("message_id").ok_or(MalformedNotice::MissingMessage)?;
    let message = ProviderMessageId::parse(message).map_err(|_| MalformedNotice::InvalidMessage)?;
    Ok(Some(MailNotice {
        mailbox: ProviderMailboxId(mailbox.to_owned()),
        message,
    }))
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
/// mailbox, another event), `401` when refused, `400` when it is not JSON
/// or a `message.received` names no readable mail, `503` when the provider
/// can't be read so it redelivers later, `500` when Macro failed.
///
/// The provider account and its account-wide webhook are shared by every
/// environment, so each one is told of every environment's mail. A mailbox
/// this environment does not have is acknowledged (`204`, so it never counts
/// toward the provider turning the webhook off) and dropped before anything
/// reads it, with a debug log and the `unknown_mailbox` count.
#[tracing::instrument(name = "agent_mailbox.webhook", skip_all, fields(outcome))]
async fn receive<Arrivals: MailArrivalUseCases>(
    State(state): State<WebhookState<Arrivals>>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    let delivery = deliver(&state, &headers, &body).await;
    tracing::Span::current().record("outcome", delivery.outcome());
    state
        .deliveries
        .add(1, &[KeyValue::new("outcome", delivery.outcome())]);
    match delivery {
        Delivery::Refused => StatusCode::UNAUTHORIZED,
        Delivery::Malformed => StatusCode::BAD_REQUEST,
        Delivery::OtherEvent | Delivery::Arrived(_) => StatusCode::NO_CONTENT,
        Delivery::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        Delivery::Failed => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

async fn deliver<Arrivals: MailArrivalUseCases>(
    state: &WebhookState<Arrivals>,
    headers: &HeaderMap,
    body: &[u8],
) -> Delivery {
    if let Err(refusal) = verify(&state.secret, headers, body, Utc::now()) {
        tracing::warn!(refusal = ?refusal, "refused a mail provider webhook delivery");
        return Delivery::Refused;
    }
    let Ok(body) = serde_json::from_slice::<serde_json::Value>(body) else {
        return Delivery::Malformed;
    };
    let notice = match notice(&body) {
        Ok(Some(notice)) => notice,
        Ok(None) => return Delivery::OtherEvent,
        Err(malformed) => {
            let reason: &'static str = malformed.into();
            tracing::warn!(
                reason,
                "refused a received-mail delivery that names no readable mail"
            );
            return Delivery::Malformed;
        }
    };
    let mailbox = notice.mailbox.clone();

    match state
        .arrivals
        .mail_arrived(notice, agent_mailbox_core::trace_context::current())
        .await
    {
        Ok(Arrival::UnknownMailbox) => {
            tracing::debug!(
                provider.mailbox_id = %mailbox.0,
                "ignored mail for a mailbox this environment does not have"
            );
            Delivery::Arrived(Arrival::UnknownMailbox)
        }
        Ok(arrival) => Delivery::Arrived(arrival),
        Err(AgentMailboxError::Unavailable) => Delivery::Unavailable,
        Err(error) => {
            // Display only: a database error's detail can name the agent.
            tracing::error!(error = %error, "could not record received mail");
            Delivery::Failed
        }
    }
}
