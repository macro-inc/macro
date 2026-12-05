//! MCP Events webhook subscription models.

#[cfg(test)]
#[path = "models_test.rs"]
mod test;

use super::filter::McpEventFilter;
use crate::domain::models::NormalizedWebhookEvent;
use chrono::{DateTime, Duration, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use uuid::Uuid;
use webhook_signature::standard::SigningSecret;

/// Event types MCP Events offers: stable public events (each is a
/// `Stage::Stable` entry of `event_stream`'s catalog, a test checks), held
/// to this list so a newly public event is offered only once it is
/// described to clients.
pub const MCP_EVENT_NAMES: &[&str] = &[
    "document.created",
    "document.updated",
    "document.deleted",
    "document.copied",
    "document.interaction",
    "channel.created",
    "channel.updated",
    "channel.deleted",
    "channel.participant_added",
    "channel.participant_removed",
    "channel.access_requested",
    "channel.picture_changed",
    "message.posted",
    "message.patched",
    "message.deleted",
    "message.attachment_created",
    "message.attachment_removed",
    "message.mentioned",
    "webhook.created",
    "webhook.updated",
    "webhook.deleted",
    "webhook.validated",
    "agent_trigger.new",
    "agent_trigger.existing",
    "agent_session.opened",
    "agent_session.turn_started",
    "agent_session.turn_ended",
    "agent_session.command_rejected",
    "agent_session.settled",
    "agent_session.waiting_for_input",
    "agent_session.input_received",
    "agent_session.stopped",
    "agent_session.renamed",
    "agent_session.deleted",
    "user.picture_changed",
    "call.started",
    "call.ended",
    "call.participant_joined",
    "call.participant_left",
    "call.recording_ready",
    "call.summarized",
    "call.ringing",
    "call.answered",
    "call.declined",
    "call.invited",
    "passwords.access_request.resolved",
];

/// Prefix of a derived subscription id.
const SUBSCRIPTION_ID_PREFIX: &str = "sub_";
/// Bytes of the key digest kept in a subscription id (128 bits).
const SUBSCRIPTION_ID_DIGEST_BYTES: usize = 16;
/// Lifetime granted when the client suggests none, or asks for no expiry.
pub const DEFAULT_TTL: Duration = Duration::hours(1);
/// Longest lifetime granted.
pub const MAX_TTL: Duration = Duration::hours(24);
/// Shortest lifetime granted; shorter suggestions are clamped up to it.
pub const MIN_TTL: Duration = Duration::minutes(1);
/// Most live subscriptions one user may hold.
pub const MAX_SUBSCRIPTIONS_PER_USER: u32 = 50;
/// Most failed callback verifications one user may cause in
/// [`VERIFICATION_WINDOW`], the allowance a plain webhook has for validations.
pub const MAX_FAILED_VERIFICATIONS: u32 = 10;
/// The window [`MAX_FAILED_VERIFICATIONS`] counts over.
pub const VERIFICATION_WINDOW: std::time::Duration = std::time::Duration::from_secs(3600);
/// Largest subscription arguments, in bytes of JSON.
pub const MAX_ARGUMENTS_BYTES: usize = 4 * 1024;
/// Largest compiled filter, in bytes of JSON. Matching reads every
/// candidate's filter, so this bounds the work per event.
pub const MAX_FILTER_BYTES: usize = 4 * 1024;
/// Queue contract version of [`McpEventQueueMessage`].
pub const MCP_EVENT_QUEUE_MESSAGE_VERSION: u8 = 1;
/// Prefix of a delivery's `webhook-id`.
const MESSAGE_ID_PREFIX: &str = "msg_";

/// The server-derived handle of a webhook subscription: `sub_` and 32 hex
/// digits of a SHA-256 over the subscription key. A routing handle, not a
/// capability.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct McpSubscriptionId(String);

impl McpSubscriptionId {
    /// Derive the id of `(principal, url, name, arguments)`, comparing
    /// `arguments` by canonical JSON (object keys sorted, no whitespace).
    #[must_use]
    pub fn derive(key: &McpSubscriptionKey) -> Self {
        let mut canonical = String::new();
        write_canonical_json(&key.arguments, &mut canonical);
        // A JSON array of strings is an unambiguous serialization of the key.
        let serialized = serde_json::Value::Array(vec![
            key.user_id.as_ref().into(),
            key.endpoint_url.as_str().into(),
            key.event_type.as_str().into(),
            canonical.into(),
        ])
        .to_string();
        let digest = Sha256::digest(serialized.as_bytes());
        let truncated = digest.get(..SUBSCRIPTION_ID_DIGEST_BYTES).unwrap_or(&[]);
        Self(format!(
            "{SUBSCRIPTION_ID_PREFIX}{}",
            hex::encode(truncated)
        ))
    }

    /// Wrap an id read back from storage.
    #[must_use]
    pub fn from_stored(value: String) -> Self {
        Self(value)
    }

    /// The id as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for McpSubscriptionId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// What identifies one webhook subscription. Every part is immutable for its
/// lifetime: a different value addresses a different subscription.
#[derive(Debug, Clone, PartialEq)]
pub struct McpSubscriptionKey {
    /// The subscriber.
    pub user_id: MacroUserIdStr<'static>,
    /// Callback URL, exactly as the client sent it.
    pub endpoint_url: String,
    /// MCP event type name.
    pub event_type: String,
    /// Subscription arguments.
    pub arguments: serde_json::Value,
}

impl McpSubscriptionKey {
    /// The derived subscription id.
    #[must_use]
    pub fn id(&self) -> McpSubscriptionId {
        McpSubscriptionId::derive(self)
    }
}

fn write_canonical_json(value: &serde_json::Value, out: &mut String) {
    match value {
        serde_json::Value::Object(map) => {
            let mut entries: Vec<_> = map.iter().collect();
            entries.sort_unstable_by(|left, right| left.0.cmp(right.0));
            out.push('{');
            for (index, (key, value)) in entries.into_iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::Value::String(key.clone()).to_string());
                out.push(':');
                write_canonical_json(value, out);
            }
            out.push('}');
        }
        serde_json::Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_canonical_json(item, out);
            }
            out.push(']');
        }
        scalar => out.push_str(&scalar.to_string()),
    }
}

/// The lifetime a client suggests for a subscription.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub enum McpTtlRequest {
    /// No suggestion (`ttlMs` absent): the server default.
    Default,
    /// `ttlMs: null`: no expiry, which Macro does not grant; a finite
    /// lifetime is granted instead.
    NoExpiry,
    /// A suggested lifetime in milliseconds.
    Millis {
        /// Milliseconds.
        value: u64,
    },
}

impl McpTtlRequest {
    /// When a subscription made at `now` expires: the suggestion, clamped to
    /// [`MIN_TTL`]..=[`MAX_TTL`], else [`DEFAULT_TTL`].
    #[must_use]
    pub fn grant(self, now: DateTime<Utc>) -> DateTime<Utc> {
        let ttl = match self {
            Self::Default | Self::NoExpiry => DEFAULT_TTL,
            Self::Millis { value } => i64::try_from(value)
                .ok()
                .and_then(Duration::try_milliseconds)
                .unwrap_or(MAX_TTL)
                .clamp(MIN_TTL, MAX_TTL),
        };
        now + ttl
    }
}

/// A subscriber's signing secret as KMS ciphertext, bound to the subscriber.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub struct McpSecretCiphertext {
    /// KMS ciphertext blob, base64.
    #[cfg_attr(feature = "inbound", schema(value_type = String, format = Byte))]
    #[serde(with = "base64_bytes")]
    pub ciphertext: Vec<u8>,
    /// The KMS key that encrypted it.
    pub kms_key_id: String,
    /// The encryption scheme.
    pub encryption_version: i16,
}

mod base64_bytes {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use serde::{Deserialize as _, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(bytes))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        STANDARD.decode(text).map_err(serde::de::Error::custom)
    }
}

/// One stored webhook subscription.
#[derive(Debug, Clone, PartialEq)]
pub struct McpEventSubscription {
    /// Row id, used by queued deliveries.
    pub id: Uuid,
    /// The subscriber.
    pub user_id: MacroUserIdStr<'static>,
    /// Derived MCP subscription id.
    pub subscription_id: McpSubscriptionId,
    /// MCP event type name.
    pub event_type: String,
    /// Subscription arguments.
    pub arguments: serde_json::Value,
    /// The compiled filter delivery evaluates.
    pub filter: McpEventFilter,
    /// Callback URL.
    pub endpoint_url: String,
    /// The signing secret, encrypted.
    pub secret: McpSecretCiphertext,
    /// When the subscription lapses unless refreshed.
    pub expires_at: DateTime<Utc>,
}

impl McpEventSubscription {
    /// Whether it is live at `now`.
    #[must_use]
    pub fn is_live(&self, now: DateTime<Utc>) -> bool {
        self.expires_at > now
    }
}

/// A subscription to create or refresh: the body of the internal subscribe
/// call the MCP server makes for the acting user.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub struct McpSubscribeRequest {
    /// What identifies the subscription; the subscriber comes from the caller.
    pub event_type: String,
    /// Subscription arguments.
    #[cfg_attr(feature = "inbound", schema(value_type = Object))]
    pub arguments: serde_json::Value,
    /// Callback URL.
    pub endpoint_url: String,
    /// The filter delivery evaluates. The caller derives it from the
    /// arguments, so a refresh sends the same one.
    #[cfg_attr(feature = "inbound", schema(value_type = Object))]
    pub filter: McpEventFilter,
    /// The new `whsec_` signing secret in plaintext, to sign the endpoint
    /// challenge.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    #[serde(with = "whsec_secret")]
    pub secret: SigningSecret,
    /// The same secret encrypted for storage.
    pub secret_ciphertext: McpSecretCiphertext,
    /// The suggested lifetime.
    pub ttl: McpTtlRequest,
}

mod whsec_secret {
    use serde::{Deserialize as _, Deserializer, Serializer};
    use webhook_signature::standard::SigningSecret;

    pub(super) fn serialize<S: Serializer>(
        secret: &SigningSecret,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&secret.expose())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<SigningSecret, D::Error> {
        let text = zeroize::Zeroizing::new(String::deserialize(deserializer)?);
        SigningSecret::parse(&text).map_err(serde::de::Error::custom)
    }
}

/// What names a subscription to remove: the body of the internal
/// unsubscribe call.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub struct McpUnsubscribeRequest {
    /// MCP event type name.
    pub event_type: String,
    /// Subscription arguments.
    #[cfg_attr(feature = "inbound", schema(value_type = Object))]
    pub arguments: serde_json::Value,
    /// Callback URL.
    pub endpoint_url: String,
}

impl McpUnsubscribeRequest {
    /// The key of `user_id`'s subscription.
    #[must_use]
    pub fn into_key(self, user_id: MacroUserIdStr<'static>) -> McpSubscriptionKey {
        McpSubscriptionKey {
            user_id,
            endpoint_url: self.endpoint_url,
            event_type: self.event_type,
            arguments: self.arguments,
        }
    }
}

/// Why an internal subscription call failed, as its error body says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub enum McpSubscriptionErrorBody {
    /// The request is invalid.
    InvalidParams {
        /// What is wrong.
        message: String,
    },
    /// No subscription has this key.
    NotFound,
    /// The user holds the most subscriptions allowed.
    ResourceExhausted {
        /// The limit.
        max: u32,
    },
    /// The user's failed callback verifications reached the hourly limit.
    VerificationsExhausted {
        /// The limit.
        max: u32,
    },
    /// The callback endpoint failed verification.
    CallbackEndpointError {
        /// The failure category.
        reason: McpEndpointFailure,
    },
    /// MCP Events is off for the acting user.
    Disabled,
    /// Something on our side failed.
    Internal,
}

/// A subscription made or refreshed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub struct McpSubscribeResult {
    /// Derived subscription id.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub id: McpSubscriptionId,
    /// When the subscription lapses unless refreshed.
    pub refresh_before: DateTime<Utc>,
    /// The filter delivery evaluates.
    #[cfg_attr(feature = "inbound", schema(value_type = Object))]
    pub filter: McpEventFilter,
}

/// Why a callback endpoint was not accepted, as the spec's `lastError`
/// categories. Never carries the endpoint's own response.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display, strum::AsRefStr,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub enum McpEndpointFailure {
    /// Unreachable or refused.
    ConnectionRefused,
    /// No response in time.
    Timeout,
    /// TLS failed.
    TlsError,
    /// A 4xx answer.
    Http4xx,
    /// A 5xx answer.
    Http5xx,
    /// Answered 2xx without echoing the challenge.
    ChallengeFailed,
}

/// The `EventOccurrence` a webhook delivery carries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpEventOccurrence {
    /// The broker event id.
    pub event_id: String,
    /// The subscription's MCP event type.
    pub name: String,
    /// When the event was taken in.
    pub timestamp: DateTime<Utc>,
    /// The broker envelope, as webhooks deliver it.
    pub data: serde_json::Value,
    /// Always `null`: Macro events are emit-only.
    pub cursor: Option<String>,
}

impl McpEventOccurrence {
    /// The occurrence of `event` for a subscription to `name`.
    #[must_use]
    pub fn new(name: &str, event: &NormalizedWebhookEvent) -> Self {
        Self {
            event_id: event.event_id.clone(),
            name: name.to_owned(),
            timestamp: event.occurred_at,
            data: event.broker_envelope.clone(),
            cursor: None,
        }
    }
}

/// The endpoint verification envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum McpControlEnvelope {
    /// Proves the endpoint wants deliveries: it echoes `challenge`.
    Verification {
        /// Single-use nonce.
        challenge: String,
    },
}

/// Versioned queue payload for delivering one event to one MCP subscription.
///
/// Shares the webhook queue; its fields differ from
/// [`crate::domain::models::WebhookEventQueueMessage`]'s, so each parses as
/// only one of the two, and a worker that predates it acknowledges it as
/// malformed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpEventQueueMessage {
    /// Queue contract version.
    pub version: u8,
    /// Subscription row to deliver to.
    pub mcp_subscription_id: Uuid,
    /// The delivery's `webhook-id`, the same on every attempt.
    pub webhook_message_id: String,
    /// Normalized broker event to deliver.
    pub event: NormalizedWebhookEvent,
}

impl McpEventQueueMessage {
    /// A message for one subscription, with a fresh `webhook-id`.
    #[must_use]
    pub fn new(mcp_subscription_id: Uuid, event: NormalizedWebhookEvent) -> Self {
        Self {
            version: MCP_EVENT_QUEUE_MESSAGE_VERSION,
            mcp_subscription_id,
            webhook_message_id: new_message_id(),
            event,
        }
    }

    /// Whether this crate reads this contract version.
    #[must_use]
    pub fn has_supported_version(&self) -> bool {
        self.version == MCP_EVENT_QUEUE_MESSAGE_VERSION
    }
}

/// A random `webhook-id`: unique per message, never derived from the event.
#[must_use]
pub fn new_message_id() -> String {
    format!("{MESSAGE_ID_PREFIX}{}", Uuid::now_v7().simple())
}

/// The result of one delivery attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpDeliveryOutcome {
    /// The endpoint accepted it.
    Delivered,
    /// Worth retrying.
    Retryable(McpEndpointFailure),
    /// Never worth retrying (410, 413, or an endpoint that is not allowed).
    Permanent,
}

/// What matching an event reads of one subscription.
#[derive(Debug, Clone, PartialEq)]
pub struct McpMatchCandidate {
    /// Row id, which a queued delivery names.
    pub id: Uuid,
    /// The subscriber.
    pub user_id: MacroUserIdStr<'static>,
    /// The compiled filter.
    pub filter: McpEventFilter,
}
