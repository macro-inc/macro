//! MCP Events (`io.modelcontextprotocol/events`) on the public MCP server.
//!
//! A connected agent subscribes to the same Macro events webhooks deliver,
//! with the same access rules, in two modes: `events/stream` holds the request
//! open and pushes each event as a notification, and `events/subscribe`
//! registers a callback URL that the document storage service verifies and
//! delivers to (`crates/webhook`, README's "MCP Events subscriptions").
//!
//! The `macro.events` type takes a request in plain words, in two steps. The
//! words alone are compiled into the exact filter language of
//! `webhook_core::mcp::filter` and shown back, with a deterministic reading
//! of the filter, without subscribing; the caller confirms by sending that
//! filter with the words, and delivery evaluates only the filter it sent. So
//! nothing a model chose is delivered before the caller has read it. Each
//! webhook event name is also a type of its own, taking optional parent ids.
//!
//! Subscriptions live in document storage (`dss.rs`); before the KMS seal a
//! subscribe's URL must be absolute `http(s)` and the user within
//! [`MAX_SUBSCRIBES_PER_WINDOW`] subscribes an hour. Streams (`stream.rs`)
//! read the event stream service's live stream as the user, at most
//! [`MAX_STREAMS_PER_USER`] per user per process. A stream reads with the
//! service's internal key, so every 30 s it checks again the credential the
//! request authenticated with (the bearer middleware's `CredentialRecheck`)
//! and ends once that stops authenticating the user: a revoked API key, or a
//! token past its expiry and the decoder's 60 s leeway. A cancel ends a
//! check still waiting, so a stalled lookup never holds a stream slot.
//!
//! The per-user flag `enable-mcp-events`, read by webhook's
//! `FlaggedMcpEvents` with the same rules document storage uses, decides
//! whether the handshake offers the extension and whether `events/*` answers
//! (otherwise `-32601`, as for a client never offered it); an open stream
//! ends at its next 30 s check once the flag is off. A user whose flags can't
//! be read is off.
//!
//! ChatGPT connecting directly is not offered MCP Events: it reaches them
//! through `services/mcp_chatgpt_service`, which forwards `events/*` under
//! `com.macro/chatgpt/` whatever credential ChatGPT's token
//! became. That profile follows the draft OpenAI implements: named types only
//! (no `macro.events`), webhook delivery, its `-32011`–`-32015` codes, and a
//! stored `chatgpt` delivery profile whose deliveries name no person. Its
//! results carry `_meta["com.macro/eventsProfile"]`, which the Worker
//! requires. It answers only where `enable-mcp-events-chatgpt` is on as well
//! as `enable-mcp-events`, and the Worker offers ChatGPT the capability only
//! when ChatGPT's `events/list` answers.

mod catalog;
mod compiler;
mod describe;
mod dss;
mod protocol;
mod stream;
#[cfg(test)]
pub(crate) mod test;

pub(crate) use compiler::ModelFilterCompiler;
pub(crate) use dss::DssEvents;
pub(crate) use protocol::{
    EXTENSION_ID, METHOD_PREFIX, RequestScope, handle, is_confirm_step, split_profile,
};

use catalog::Selection;
use compiler::{CompileError, FilterCompiler};
use dss::{EventSource, StoreError, SubscriptionStore};
use lru::LruCache;
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use webhook_core::mcp::filter::McpEventFilter;
use webhook_core::mcp::models::{
    MAX_ARGUMENTS_BYTES, McpDeliveryProfile, McpEndpointFailure, McpSecretCiphertext,
    McpSubscribeRequest, McpSubscribeResult, McpSubscriptionErrorBody, McpTtlRequest,
    McpUnsubscribeRequest,
};
use webhook_core::mcp::ports::{McpEventsAccess, McpEventsRollout};
use webhook_signature::standard::SigningSecret;

/// Compiled requests kept per process, so reopening a stream with the same
/// words costs no model call.
const COMPILED_CACHE_ENTRIES: NonZeroUsize = match NonZeroUsize::new(1024) {
    Some(entries) => entries,
    None => NonZeroUsize::MIN,
};
/// Streams one user may hold open on one process. Each holds one event
/// stream from the event stream service per distinct `ids` in its filter.
pub(crate) const MAX_STREAMS_PER_USER: u8 = 5;
/// Subscribes one user may send in [`LIMIT_WINDOW`]. Each seals the
/// signing secret with KMS before the document storage service sees it. A
/// user at the subscription cap who refreshes every subscription at half its
/// default TTL sends 100 an hour; this allows twice that.
pub(crate) const MAX_SUBSCRIBES_PER_WINDOW: u32 =
    4 * webhook_core::mcp::models::MAX_SUBSCRIPTIONS_PER_USER;
/// Requests in words one user may have compiled in [`LIMIT_WINDOW`]. Each
/// distinct wording not already compiled on this process is one model call;
/// this is enough to word every subscription a user may hold within the hour.
pub(crate) const MAX_COMPILES_PER_WINDOW: u32 =
    webhook_core::mcp::models::MAX_SUBSCRIPTIONS_PER_USER;
/// The window [`MAX_SUBSCRIBES_PER_WINDOW`] and [`MAX_COMPILES_PER_WINDOW`]
/// count over.
const LIMIT_WINDOW: std::time::Duration = std::time::Duration::from_secs(3600);

/// Encrypts a subscriber's signing secret for storage.
// Object-safe (`async_trait`): `McpEvents` holds it as `Arc<dyn SecretSealer>`
// so tests can stand in for KMS.
#[async_trait::async_trait]
pub(crate) trait SecretSealer: Send + Sync {
    async fn seal(
        &self,
        user: &MacroUserIdStr<'static>,
        profile: McpDeliveryProfile,
        secret: &SigningSecret,
    ) -> Result<McpSecretCiphertext, rootcause::Report>;
}

#[async_trait::async_trait]
impl<K> SecretSealer for webhook_outbound::KmsMcpSecretCipher<K>
where
    K: macro_kms::Kms + Clone + 'static,
{
    async fn seal(
        &self,
        user: &MacroUserIdStr<'static>,
        profile: McpDeliveryProfile,
        secret: &SigningSecret,
    ) -> Result<McpSecretCiphertext, rootcause::Report> {
        webhook_core::mcp::ports::McpSecretCipher::encrypt(self, user, profile, secret)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())
    }
}

/// Whether MCP Events is on for a user (`enable-mcp-events`). Off whenever
/// the rollout can't be read.
// Object-safe (`async_trait`): `McpEvents` holds it as `Arc<dyn EventsRollout>`
// so tests can turn it off.
#[async_trait::async_trait]
pub(crate) trait EventsRollout: Send + Sync {
    async fn access_for(&self, user: &MacroUserIdStr<'_>) -> McpEventsAccess;
}

/// [`EventsRollout`] over the document storage service's rollout, which reads
/// the same flags with the same rules.
pub(crate) struct Rollout<R>(pub(crate) R);

#[async_trait::async_trait]
impl<R: McpEventsRollout> EventsRollout for Rollout<R> {
    async fn access_for(&self, user: &MacroUserIdStr<'_>) -> McpEventsAccess {
        self.0
            .access_for(user)
            .await
            .unwrap_or(McpEventsAccess::OFF)
    }
}

/// The same answer for everyone: off for a deployment with no flag client.
pub(crate) struct FixedRollout(pub(crate) McpEventsAccess);

#[async_trait::async_trait]
impl EventsRollout for FixedRollout {
    async fn access_for(&self, _user: &MacroUserIdStr<'_>) -> McpEventsAccess {
        self.0
    }
}

/// Counts each user's requests of one kind, in a store every replica shares.
#[async_trait::async_trait]
pub(crate) trait UserLimiter: Send + Sync {
    /// Count one request: `false` once the user's window is spent.
    async fn admit(&self, user: &MacroUserIdStr<'static>) -> Result<bool, rootcause::Report>;
}

/// [`UserLimiter`] over the shared rate limiter: `max` per [`LIMIT_WINDOW`]
/// under `key`.
pub(crate) struct RateLimited<R> {
    service: R,
    key: &'static str,
    max: u32,
}

impl<R> RateLimited<R> {
    /// [`MAX_SUBSCRIBES_PER_WINDOW`] subscribes.
    pub(crate) fn subscribes(service: R) -> Self {
        Self {
            service,
            key: "mcp-events-subscribes",
            max: MAX_SUBSCRIBES_PER_WINDOW,
        }
    }

    /// [`MAX_COMPILES_PER_WINDOW`] compiles.
    pub(crate) fn compiles(service: R) -> Self {
        Self {
            service,
            key: "mcp-events-compiles",
            max: MAX_COMPILES_PER_WINDOW,
        }
    }
}

#[async_trait::async_trait]
impl<R: rate_limit_core::RateLimitService> UserLimiter for RateLimited<R> {
    async fn admit(&self, user: &MacroUserIdStr<'static>) -> Result<bool, rootcause::Report> {
        let key = rate_limit_core::RateLimitKey::builder(&self.key)
            .append(&user.as_ref())
            .finish();
        let config = rate_limit_core::RateLimitConfig::new(u64::from(self.max), LIMIT_WINDOW);
        Ok(self.service.check_rate_limit(key, config).await?.is_ok())
    }
}

/// Why an `events/*` request failed, as the extension's error codes.
#[derive(Debug, thiserror::Error)]
pub(crate) enum EventsError {
    #[error("{0}")]
    InvalidParams(String),
    #[error("unknown event type")]
    UnknownEvent,
    #[error("no subscription has this name, arguments and URL")]
    UnknownSubscription,
    #[error("too many {limit}")]
    ResourceExhausted {
        limit: &'static str,
        max: Option<u32>,
    },
    #[error("{feature} `{value}` is not supported")]
    Unsupported {
        feature: &'static str,
        value: String,
    },
    #[error("the callback endpoint failed verification")]
    CallbackEndpoint(McpEndpointFailure),
    #[error("AI usage is not available: {0}")]
    NotAdmitted(String),
    /// A request in words was compiled; the caller confirms the filter, by
    /// sending `arguments`, before anything is subscribed. The display leaves
    /// out the filter and the words, which may name people.
    #[error("the compiled filter awaits the caller's confirmation")]
    ConfirmFilter {
        arguments: serde_json::Value,
        compiled: Compiled,
    },
    /// The document storage service has MCP Events off for this user.
    #[error("MCP Events is not enabled")]
    Disabled,
    #[error("internal error")]
    Internal(rootcause::Report),
}

impl From<StoreError> for EventsError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Refused(body) => match body {
                McpSubscriptionErrorBody::InvalidParams { message } => Self::InvalidParams(message),
                McpSubscriptionErrorBody::NotFound => Self::UnknownSubscription,
                McpSubscriptionErrorBody::ResourceExhausted { max } => Self::ResourceExhausted {
                    limit: "subscriptions",
                    max: Some(max),
                },
                McpSubscriptionErrorBody::VerificationsExhausted { max } => {
                    Self::ResourceExhausted {
                        limit: "failed callback verifications per hour",
                        max: Some(max),
                    }
                }
                McpSubscriptionErrorBody::CallbackEndpointError { reason } => {
                    Self::CallbackEndpoint(reason)
                }
                McpSubscriptionErrorBody::Disabled => Self::Disabled,
                McpSubscriptionErrorBody::Internal => {
                    Self::Internal(rootcause::Report::new(StoreError::Refused(body)).into_dynamic())
                }
            },
            StoreError::Internal(report) => Self::Internal(report),
        }
    }
}

impl From<CompileError> for EventsError {
    fn from(error: CompileError) -> Self {
        match error {
            CompileError::Refused(reason) => Self::InvalidParams(format!(
                "this request cannot be expressed as a Macro event filter: {reason}"
            )),
            CompileError::NotAdmitted(error) => Self::NotAdmitted(error.to_string()),
            CompileError::Internal(report) => Self::Internal(report),
        }
    }
}

/// A selection compiled into the filter delivery evaluates.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Compiled {
    pub(crate) filter: McpEventFilter,
    /// A reading of the filter in words, derived from the filter alone.
    pub(crate) interpretation: String,
}

impl Compiled {
    fn new(filter: McpEventFilter) -> Self {
        let interpretation = describe::describe(&filter);
        Self {
            filter,
            interpretation,
        }
    }
}

/// An `events/subscribe` request, parsed.
pub(crate) struct Subscribe {
    pub(crate) name: String,
    pub(crate) arguments: serde_json::Value,
    pub(crate) url: String,
    pub(crate) secret: SigningSecret,
    pub(crate) ttl: McpTtlRequest,
    /// Whose conventions its deliveries follow.
    pub(crate) profile: McpDeliveryProfile,
}

/// An `events/unsubscribe` request, parsed.
pub(crate) struct Unsubscribe {
    pub(crate) name: String,
    pub(crate) arguments: serde_json::Value,
    pub(crate) url: String,
}

/// A subscription made or refreshed, with the filter it delivers by.
pub(crate) struct Subscribed {
    pub(crate) result: McpSubscribeResult,
    pub(crate) compiled: Compiled,
}

/// Compiled filters by (user, wording), each behind a cell its first caller
/// fills.
type CompiledCache = LruCache<(String, String), Arc<tokio::sync::OnceCell<McpEventFilter>>>;

/// Refuse a callback URL that is not an absolute `http` or `https` URL with
/// a host. Which scheme and address are allowed is the document storage
/// service's check; this only keeps a malformed URL from costing a seal.
fn check_callback_url(url: &str) -> Result<(), EventsError> {
    let parsed = url::Url::parse(url).ok();
    if url.contains('\0')
        || !parsed.is_some_and(|parsed| {
            matches!(parsed.scheme(), "http" | "https") && parsed.host().is_some()
        })
    {
        return Err(EventsError::InvalidParams(
            "delivery.url must be an absolute http or https URL".to_owned(),
        ));
    }
    Ok(())
}

/// Events for the public MCP server: compiling selections, webhook
/// subscriptions through the document storage service, and the source
/// streams read.
pub(crate) struct McpEvents {
    compiler: Arc<dyn FilterCompiler>,
    store: Arc<dyn SubscriptionStore>,
    source: Arc<dyn EventSource>,
    sealer: Arc<dyn SecretSealer>,
    subscribes: Arc<dyn UserLimiter>,
    compiles: Arc<dyn UserLimiter>,
    rollout: Arc<dyn EventsRollout>,
    /// One cell per user and wording, so concurrent first requests share one
    /// model call; a failed call leaves the cell empty for the next.
    compiled: Mutex<CompiledCache>,
    open_streams: Arc<Mutex<HashMap<String, u8>>>,
}

impl McpEvents {
    pub(crate) fn new(
        compiler: Arc<dyn FilterCompiler>,
        store: Arc<dyn SubscriptionStore>,
        source: Arc<dyn EventSource>,
        sealer: Arc<dyn SecretSealer>,
        subscribes: Arc<dyn UserLimiter>,
        compiles: Arc<dyn UserLimiter>,
        rollout: Arc<dyn EventsRollout>,
    ) -> Self {
        Self {
            compiler,
            store,
            source,
            sealer,
            subscribes,
            compiles,
            rollout,
            compiled: Mutex::new(LruCache::new(COMPILED_CACHE_ENTRIES)),
            open_streams: Arc::default(),
        }
    }

    /// Whether this user may use MCP Events now.
    pub(crate) async fn access_for(&self, user: &MacroUserIdStr<'_>) -> McpEventsAccess {
        self.rollout.access_for(user).await
    }

    /// The filter a selection delivers by: a named type's event and ids, or
    /// the filter a request in words was confirmed with. Words without one
    /// are compiled through the model, once per user and wording on this
    /// process and within [`MAX_COMPILES_PER_WINDOW`] model calls an hour, and
    /// come back as `ConfirmFilter`.
    async fn compile(
        &self,
        user: &MacroUserIdStr<'static>,
        selection: &Selection,
    ) -> Result<Compiled, EventsError> {
        let filter = match selection {
            Selection::Event {
                name,
                ids,
                conditions,
            } => catalog::event_filter(name, ids.as_deref(), conditions),
            Selection::Query {
                filter: Some(filter),
                ..
            } => filter.clone(),
            Selection::Query {
                query,
                filter: None,
            } => {
                let key = (user.as_ref().to_owned(), query.clone());
                let cell = self
                    .compiled
                    .lock()
                    .map_err(|_| {
                        EventsError::Internal(rootcause::report!("filter cache poisoned"))
                    })?
                    .get_or_insert(key, Arc::default)
                    .clone();
                // A model call is admitted against the user's compile
                // allowance; a wording already compiled here costs nothing.
                let filter = cell
                    .get_or_try_init(|| async {
                        if !self
                            .compiles
                            .admit(user)
                            .await
                            .map_err(EventsError::Internal)?
                        {
                            return Err(EventsError::ResourceExhausted {
                                limit: "requests in words compiled per hour",
                                max: Some(MAX_COMPILES_PER_WINDOW),
                            });
                        }
                        Ok(self.compiler.compile(user, query).await?)
                    })
                    .await?
                    .clone();
                filter
                    .validate()
                    .map_err(|error| EventsError::InvalidParams(error.to_string()))?;
                // Offer only what can be confirmed: the arguments that carry
                // the filter must fit the subscription's own limit.
                let arguments = catalog::query_arguments(query, &filter);
                if arguments.to_string().len() > MAX_ARGUMENTS_BYTES {
                    return Err(EventsError::InvalidParams(format!(
                        "the filter this request compiles to is too large to confirm (the \
                         arguments carrying it must be at most {MAX_ARGUMENTS_BYTES} bytes of \
                         JSON); ask for less"
                    )));
                }
                return Err(EventsError::ConfirmFilter {
                    arguments,
                    compiled: Compiled::new(filter),
                });
            }
        };
        filter
            .validate()
            .map_err(|error| EventsError::InvalidParams(format!("arguments.filter: {error}")))?;
        Ok(Compiled::new(filter))
    }

    /// Create or refresh a webhook subscription. Its filter is part of its
    /// arguments, so subscribing costs no model call; words without a filter
    /// are compiled and shown back before anything is sealed or stored. The
    /// URL's form and the user's subscribe allowance are checked before the
    /// secret is sealed; the document storage service checks the rest.
    pub(crate) async fn subscribe(
        &self,
        user: &MacroUserIdStr<'static>,
        request: Subscribe,
    ) -> Result<Subscribed, EventsError> {
        let selection = catalog::selection(&request.name, &request.arguments)?;
        check_callback_url(&request.url)?;
        let compiled = self.compile(user, &selection).await?;
        if !self
            .subscribes
            .admit(user)
            .await
            .map_err(EventsError::Internal)?
        {
            return Err(EventsError::ResourceExhausted {
                limit: "subscribe requests per hour",
                max: Some(MAX_SUBSCRIBES_PER_WINDOW),
            });
        }
        let secret_ciphertext = self
            .sealer
            .seal(user, request.profile, &request.secret)
            .await
            .map_err(EventsError::Internal)?;
        let body = McpSubscribeRequest {
            event_type: request.name,
            arguments: selection.arguments(),
            endpoint_url: request.url,
            filter: compiled.filter,
            secret: request.secret,
            secret_ciphertext,
            ttl: request.ttl,
            profile: request.profile,
        };
        let result = self.store.subscribe(user, &body).await?;
        // Document storage from before delivery profiles refuses the field,
        // so this is a second guard: a row stored under another profile
        // would deliver to a ChatGPT endpoint unredacted. Refuse, rather than
        // answer as if it were ChatGPT's (its secret is sealed for ChatGPT,
        // which an MCP delivery cannot open).
        if result.profile != request.profile {
            return Err(EventsError::Internal(rootcause::report!(
                "document storage stored delivery profile {} for a {} subscription",
                result.profile,
                request.profile
            )));
        }
        let compiled = Compiled::new(result.filter.clone());
        Ok(Subscribed { result, compiled })
    }

    /// Remove a webhook subscription.
    pub(crate) async fn unsubscribe(
        &self,
        user: &MacroUserIdStr<'static>,
        request: Unsubscribe,
    ) -> Result<(), EventsError> {
        let selection = catalog::selection(&request.name, &request.arguments)?;
        let body = McpUnsubscribeRequest {
            event_type: request.name,
            arguments: selection.arguments(),
            endpoint_url: request.url,
        };
        Ok(self.store.unsubscribe(user, &body).await?)
    }

    /// Hold one of the user's stream slots for as long as the guard lives.
    fn claim_stream(&self, user: &MacroUserIdStr<'static>) -> Result<StreamSlot, EventsError> {
        let mut open = self
            .open_streams
            .lock()
            .map_err(|_| EventsError::Internal(rootcause::report!("stream slots poisoned")))?;
        let count = open.entry(user.as_ref().to_owned()).or_default();
        if *count >= MAX_STREAMS_PER_USER {
            return Err(EventsError::ResourceExhausted {
                limit: "streams",
                max: Some(u32::from(MAX_STREAMS_PER_USER)),
            });
        }
        *count += 1;
        Ok(StreamSlot {
            user: user.as_ref().to_owned(),
            open: Arc::clone(&self.open_streams),
        })
    }
}

/// One open stream counted against its user; released on drop.
pub(crate) struct StreamSlot {
    user: String,
    open: Arc<Mutex<HashMap<String, u8>>>,
}

impl Drop for StreamSlot {
    fn drop(&mut self) {
        if let Ok(mut open) = self.open.lock()
            && let Some(count) = open.get_mut(&self.user)
        {
            *count = count.saturating_sub(1);
            if *count == 0 {
                open.remove(&self.user);
            }
        }
    }
}
