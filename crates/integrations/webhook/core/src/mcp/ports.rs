//! Ports of MCP Events webhook subscriptions.

use super::filter::McpEventFilter;
use super::models::{
    McpDeliveryOutcome, McpDeliveryProfile, McpEndpointFailure, McpEventQueueMessage,
    McpEventSubscription, McpMatchCandidate, McpPreviousSecret, McpSecretCiphertext,
    McpSubscribeRequest, McpSubscribeResult, McpSubscriptionId, McpSubscriptionKey,
};
use crate::models::{NormalizedWebhookEvent, WebhookWorkerDisposition};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use std::future::Future;
use uuid::Uuid;
use webhook_signature::standard::SigningSecret;

/// A subscription row to insert, or to refresh in place when its user and
/// subscription id already have one.
#[derive(Debug, Clone)]
pub struct McpSubscriptionUpsert {
    /// Row id used when inserting.
    pub id: Uuid,
    /// The key it was derived from.
    pub key: McpSubscriptionKey,
    /// Its derived id.
    pub subscription_id: McpSubscriptionId,
    /// The compiled filter.
    pub filter: McpEventFilter,
    /// The new encrypted secret.
    pub secret: McpSecretCiphertext,
    /// The stored secret's ciphertext when the row was read, `None` when
    /// there was no row: the refresh was decided against that row, so it is
    /// not written over a row that has changed since.
    pub read_secret: Option<Vec<u8>>,
    /// The secret this refresh replaced, or the one an earlier refresh
    /// replaced while its window lasts.
    pub previous_secret: Option<McpPreviousSecret>,
    /// Whose conventions its deliveries follow.
    pub profile: McpDeliveryProfile,
    /// The granted expiry.
    pub expires_at: DateTime<Utc>,
}

/// What storing a subscription did.
#[derive(Debug, Clone, PartialEq)]
pub enum McpStoreOutcome {
    /// Stored or refreshed.
    Stored(Box<McpEventSubscription>),
    /// The user already holds the most subscriptions allowed.
    QuotaExceeded,
    /// The row is no longer the one read: another refresh wrote it first,
    /// it was deleted, or it is kept under another profile.
    Changed,
}

/// What a user already holds, read before a subscribe calls their endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McpLiveStanding {
    /// Live subscriptions other than the one being made or refreshed.
    pub others: u32,
    /// Whether a live subscription of theirs is to the requested URL.
    pub endpoint_verified: bool,
}

/// Who holds a live subscription, and what those subscriptions can match.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct McpLiveSubscriptions {
    /// The owner of each live subscription, at most
    /// [`LIVE_SUBSCRIBERS_MAX_ROWS`](super::live_subscribers::LIVE_SUBSCRIBERS_MAX_ROWS)
    /// plus one, so the caller can tell a full read from a cut one. A user
    /// appears once per subscription.
    pub user_ids: Vec<String>,
    /// The asked-about event names that a live subscription can match.
    pub event_names: Vec<String>,
}

/// Storage of MCP webhook subscriptions.
pub trait McpSubscriptionRepo: Clone + Send + Sync + 'static {
    /// Repository error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// One user's subscription by derived id, expired or not.
    fn get(
        &self,
        user_id: &MacroUserIdStr<'static>,
        subscription_id: &McpSubscriptionId,
    ) -> impl Future<Output = Result<Option<McpEventSubscription>, Self::Err>> + Send;

    /// A live subscription by row id.
    fn get_live(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<McpEventSubscription>, Self::Err>> + Send;

    /// Insert if there was no row and still is none, or refresh the secrets,
    /// filter and expiry of the existing row if it still holds
    /// `upsert.read_secret` and `upsert.profile`,
    /// unless the user would then hold more than `max` live subscriptions.
    /// Expired rows do not count. Serialized per user, so
    /// concurrent subscribes cannot pass the limit together.
    fn store_within_quota(
        &self,
        upsert: McpSubscriptionUpsert,
        max: u32,
    ) -> impl Future<Output = Result<McpStoreOutcome, Self::Err>> + Send;

    /// Delete one user's subscription; whether a row was deleted.
    fn delete(
        &self,
        user_id: &MacroUserIdStr<'static>,
        subscription_id: &McpSubscriptionId,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Delete up to [`SWEEP_BATCH`](super::service::SWEEP_BATCH) expired
    /// subscriptions of any user, oldest first; how many were deleted.
    fn delete_expired_batch(&self) -> impl Future<Output = Result<u64, Self::Err>> + Send;

    /// The user's live subscriptions other than `subscription_id`, and
    /// whether one of them is to `endpoint_url`, which means the endpoint was
    /// verified for them.
    fn live_standing(
        &self,
        user_id: &MacroUserIdStr<'static>,
        endpoint_url: &str,
        subscription_id: &McpSubscriptionId,
    ) -> impl Future<Output = Result<McpLiveStanding, Self::Err>> + Send;

    /// Who holds a live subscription, and which of `event_names` (at most
    /// [`MCP_EVENT_NAMES`](super::models::MCP_EVENT_NAMES)) a live
    /// subscription can match, read together.
    fn list_live_subscribers(
        &self,
        event_names: &[&str],
    ) -> impl Future<Output = Result<McpLiveSubscriptions, Self::Err>> + Send;

    /// Live subscriptions of any of `user_ids` whose filter names
    /// `event_name`, with only what matching reads.
    fn list_match_candidates(
        &self,
        user_ids: &[String],
        event_name: &str,
    ) -> impl Future<Output = Result<Vec<McpMatchCandidate>, Self::Err>> + Send;
}

/// Counts each user's callback verifications that fail. A verification is a
/// signed POST to a URL the caller chose; one that fails went to an endpoint
/// that did not agree to it, so these are what is limited.
pub trait McpVerificationLimiter: Clone + Send + Sync + 'static {
    /// One attempt taken from the user's allowance.
    type Ticket: Send;

    /// Take an attempt; `None` when the user has none left in this window.
    fn take(
        &self,
        user_id: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Option<Self::Ticket>, rootcause::Report>> + Send;

    /// Return an attempt that did not reach an unwilling endpoint: the
    /// verification passed, or the URL was refused before any request.
    fn give_back(&self, ticket: Self::Ticket) -> impl Future<Output = ()> + Send;
}

/// A user's place in the MCP Events rollout (`enable-mcp-events`, and
/// `enable-mcp-events-chatgpt` for ChatGPT's profile).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McpEventsAccess {
    /// Whether the user may subscribe and receive deliveries.
    pub events: bool,
    /// Whether ChatGPT's profile is on too; it needs [`Self::events`] as well.
    pub chatgpt: bool,
}

impl McpEventsAccess {
    /// Every part of MCP Events on.
    pub const ON: Self = Self {
        events: true,
        chatgpt: true,
    };
    /// Every part of MCP Events off.
    pub const OFF: Self = Self {
        events: false,
        chatgpt: false,
    };

    /// Whether subscribing and delivering under `profile` is on: MCP Events,
    /// and for ChatGPT's profile its own flag too.
    #[must_use]
    pub fn allows(self, profile: McpDeliveryProfile) -> bool {
        self.events && (profile != McpDeliveryProfile::Chatgpt || self.chatgpt)
    }
}

/// The rollout could not be read; callers treat the user as off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the MCP Events rollout could not be read")]
pub struct McpRolloutUnavailable;

/// Who may use MCP Events, decided per user. Subscribing and every delivery
/// ask it, so turning a user off also stops their existing subscriptions.
pub trait McpEventsRollout: Clone + Send + Sync + 'static {
    /// The user's rollout, or [`McpRolloutUnavailable`] when it can't be
    /// read.
    fn access_for(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<McpEventsAccess, McpRolloutUnavailable>> + Send;
}

/// MCP Events on for everyone: a local stack, which reads no PostHog flags.
#[derive(Debug, Clone, Copy, Default)]
pub struct McpEventsOn;

impl McpEventsRollout for McpEventsOn {
    async fn access_for(
        &self,
        _user_id: &MacroUserIdStr<'_>,
    ) -> Result<McpEventsAccess, McpRolloutUnavailable> {
        Ok(McpEventsAccess::ON)
    }
}

/// Decrypts a subscriber's signing secret.
pub trait McpSecretCipher: Clone + Send + Sync + 'static {
    /// Cipher error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Encrypt `secret` so only `user_id`'s rows of `profile` decrypt it.
    fn encrypt(
        &self,
        user_id: &MacroUserIdStr<'static>,
        profile: McpDeliveryProfile,
        secret: &SigningSecret,
    ) -> impl Future<Output = Result<McpSecretCiphertext, Self::Err>> + Send;

    /// Decrypt a secret stored for `user_id`.
    fn decrypt(
        &self,
        user_id: &MacroUserIdStr<'static>,
        ciphertext: &McpSecretCiphertext,
    ) -> impl Future<Output = Result<SigningSecret, Self::Err>> + Send;
}

/// Sends signed requests to subscribers' callback endpoints, over the same
/// guarded path as webhook deliveries.
pub trait McpEndpointClient: Clone + Send + Sync + 'static {
    /// Prove the endpoint wants deliveries: POST a signed verification
    /// envelope and require the challenge echoed back.
    fn verify(
        &self,
        endpoint_url: &str,
        secret: &SigningSecret,
        subscription_id: &McpSubscriptionId,
    ) -> impl Future<Output = Result<(), McpEndpointVerifyError>> + Send;

    /// POST one delivery, signed with `secret` and, during a rotation, also
    /// with `previous` (Standard Webhooks' space-separated signatures).
    fn deliver(
        &self,
        endpoint_url: &str,
        secret: &SigningSecret,
        previous: Option<&SigningSecret>,
        subscription_id: &McpSubscriptionId,
        message_id: &str,
        body: Vec<u8>,
    ) -> impl Future<Output = McpDeliveryOutcome> + Send;
}

/// Why an endpoint was not verified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum McpEndpointVerifyError {
    /// The URL is malformed, not HTTPS, or names a host Macro does not call.
    #[error("{0}")]
    InvalidUrl(&'static str),
    /// The endpoint failed verification.
    #[error("callback endpoint failed: {0}")]
    Failed(McpEndpointFailure),
}

/// Queues one delivery to one subscription.
pub trait McpEventEnqueuer: Clone + Send + Sync + 'static {
    /// Enqueuer error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Enqueue a delivery.
    fn enqueue_mcp(
        &self,
        message: McpEventQueueMessage,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// Matches an ingested event to MCP subscriptions and queues their
/// deliveries. Driven by webhook ingestion with the same audience webhooks
/// get.
pub trait McpEventFanout: Clone + Send + Sync + 'static {
    /// Queue `event` to every live subscription of the `audience` (personal
    /// workspace ids are user ids; team ids match nothing) whose filter
    /// matches; how many were queued.
    fn fan_out(
        &self,
        event: &NormalizedWebhookEvent,
        audience: &[String],
    ) -> impl Future<Output = Result<usize, McpSubscriptionError>> + Send;

    /// Whether an `event_name` event could reach a subscription, without a
    /// query. Ingestion skips an event no webhook names only when this says
    /// no.
    fn may_want(&self, event_name: &str) -> bool;
}

/// Ingestion without MCP subscriptions.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoMcpFanout;

impl McpEventFanout for NoMcpFanout {
    async fn fan_out(
        &self,
        _event: &NormalizedWebhookEvent,
        _audience: &[String],
    ) -> Result<usize, McpSubscriptionError> {
        Ok(0)
    }
    fn may_want(&self, _event_name: &str) -> bool {
        false
    }
}

/// Creates, refreshes and removes MCP webhook subscriptions.
pub trait McpEventSubscriptionService: Clone + Send + Sync + 'static {
    /// Make or refresh `user_id`'s subscription.
    fn subscribe(
        &self,
        user_id: MacroUserIdStr<'static>,
        request: McpSubscribeRequest,
    ) -> impl Future<Output = Result<McpSubscribeResult, McpSubscriptionError>> + Send;

    /// Remove `user_id`'s subscription with this key.
    fn unsubscribe(
        &self,
        key: McpSubscriptionKey,
    ) -> impl Future<Output = Result<(), McpSubscriptionError>> + Send;
}

/// Delivers one queued event to one MCP subscription.
pub trait McpEventDeliveryService: Clone + Send + Sync + 'static {
    /// Deliver `message`, received for the `receive_count`th time, and say
    /// what to do with its receipt.
    fn deliver(
        &self,
        message: McpEventQueueMessage,
        receive_count: u32,
    ) -> impl Future<Output = WebhookWorkerDisposition> + Send;
}

/// Why a subscription request failed.
#[derive(Debug, thiserror::Error)]
pub enum McpSubscriptionError {
    /// The request is invalid.
    #[error("{0}")]
    InvalidParams(String),
    /// No subscription has this key.
    #[error("no subscription matches")]
    NotFound,
    /// The user holds the most subscriptions allowed.
    #[error("at most {max} subscriptions")]
    ResourceExhausted {
        /// The limit.
        max: u32,
    },
    /// The user's failed callback verifications reached the hourly limit.
    #[error("at most {max} failed callback verifications an hour")]
    VerificationsExhausted {
        /// The limit.
        max: u32,
    },
    /// The callback endpoint failed verification.
    #[error("callback endpoint failed: {0}")]
    CallbackEndpoint(McpEndpointFailure),
    /// MCP Events is off for the user, or their rollout can't be read.
    #[error("mcp events are not enabled for this user")]
    Disabled,
    /// Storage, KMS or the queue failed.
    #[error("internal mcp subscription error: {0:?}")]
    Internal(rootcause::Report),
}

impl McpSubscriptionError {
    /// An internal error from any adapter error.
    pub fn internal(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Internal(rootcause::Report::new(error).into_dynamic())
    }
}

/// A worker without MCP delivery. It leaves MCP messages on the queue for a
/// worker that has it, so none is lost to a misconfigured one; the queue's
/// redrive policy moves them aside if no such worker exists.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoMcpDelivery;

/// How long [`NoMcpDelivery`] hides a message before another worker sees it.
const NO_MCP_DELIVERY_DELAY: std::time::Duration = std::time::Duration::from_secs(30);

impl McpEventDeliveryService for NoMcpDelivery {
    async fn deliver(
        &self,
        message: McpEventQueueMessage,
        _receive_count: u32,
    ) -> WebhookWorkerDisposition {
        tracing::warn!(
            mcp_subscription_id = %message.mcp_subscription_id,
            "mcp event message reached a worker without mcp delivery"
        );
        WebhookWorkerDisposition::RetryAfter(NO_MCP_DELIVERY_DELAY)
    }
}
