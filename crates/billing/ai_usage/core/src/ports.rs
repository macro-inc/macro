//! Cost model types and the ports the crate is built around.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use serde::{Deserialize, Serialize};
use std::pin::Pin;
use std::sync::LazyLock;
use thiserror::Error;
use utoipa::ToSchema;

use super::financial::{
    AuthorizedInvocation, BeginInvocation, FinalizeInvocation, FinancialResult,
    FundingAuthorization, InvocationId, InvocationRecord, PendingInvocations, ProviderModel,
    RateSnapshot, Recorded,
};

/// The reserved system user recorded for completions with no originating
/// end-user (background tasks, internal summarization, …).
///
/// Building a [`MacroUserIdStr`] parses the id at runtime (there is no
/// `const fn` constructor), so this is a `LazyLock` rather than a literal
/// `const`. Deref yields a `&'static MacroUserIdStr`; clone it when an owned
/// value is needed.
pub static SYSTEM_USER_ID: LazyLock<MacroUserIdStr<'static>> = LazyLock::new(|| {
    MacroUserIdStr::try_from("macro|ai-system@macro.com".to_string())
        .expect("system user id is valid")
});

/// Everything we use AI for. The wire / DB form of each variant is its
/// `snake_case` name.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    ToSchema,
    strum::Display,
    strum::EnumString,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum AiFeature {
    /// Interactive chat.
    Chat,
    /// User memory generation.
    Memory,
    /// Scheduled actions / automations.
    Automation,
    /// The dynamic (structured) completions API.
    DynamicCompletionsApi,
    /// Automatic chat renaming.
    ChatRename,
    /// Call recording summarization.
    CallSummary,
    /// Channel bots.
    ChannelBot,
    /// Retired AI projection materialization; kept so historical usage rows
    /// still parse.
    AiProjection,
    /// In-document AI editing (the ai-editing-worker).
    AiEditing,
    /// Import pipeline agent sessions (connector gathers + Notion imports).
    Import,
    /// In-process ACP agent sessions (the in-memory harness).
    AgentSession,
    /// Choosing the repository an agent session's first prompt belongs to.
    AgentRepositoryChoice,
    /// Choosing Chat or Code for a prompt sent from the agent composer's Auto mode.
    AgentModeChoice,
    /// The live one-line status summarizing a running agent session's tool calls.
    AgentActivitySummary,
    /// User-confirmed audio transcription.
    Dictation,
    /// Image generation and editing.
    ImageGeneration,
    /// Classifying signal email threads for the Focus view.
    EmailFocus,
    /// Web search and page fetches for agents and the SDK.
    WebSearch,
    /// In-place translation of message segments.
    MessageTranslation,
    /// An agent session its opener made non-billable: background work the
    /// user didn't ask for turn by turn. Recorded, never billed.
    NonBillableAgentSession,
    /// Checking an event routine's trigger condition before it runs.
    RoutineCondition,
    /// Rewriting a routine's code for a newer SDK before it runs: upkeep
    /// Macro owes the user, so it is recorded and never billed.
    RoutineCodeUpgrade,
    /// A reply draft written by a model the person chose from their plan.
    EmailDraftReply,
    /// A reply draft written by the free model. Recorded, never billed.
    EmailDraftReplyFree,
}

/// Strip a provider prefix from a routing id, yielding the bare model api id
/// that [`ai_pricing`](UsageRepo::get_pricing) is keyed on.
///
/// Chat routes models as `provider/model` (`anthropic/claude-opus-5`) while
/// one-shot callers pass the bare id. Pricing and stored usage always use the
/// bare form so a price resolves either way.
pub fn normalize_model_id(model: &str) -> &str {
    match model.rsplit_once('/') {
        Some((_, bare)) if !bare.is_empty() => bare,
        _ => model,
    }
}

/// The provider segment of a routing id (`fireworks` in `fireworks/kimi-k3`),
/// or `None` for a bare id, whose provider the caller did not say.
pub fn model_provider(model: &str) -> Option<&str> {
    match model.split_once('/') {
        Some((provider, bare)) if !provider.is_empty() && !bare.is_empty() => Some(provider),
        _ => None,
    }
}

/// The billable quantity for one AI invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageAmount {
    /// Token-based inference. The dimensions are disjoint: a token counted in
    /// one is never counted in another, whatever the provider's own reporting.
    Tokens {
        /// Input tokens neither read from nor written to a prompt cache.
        input: u64,
        /// Tokens generated in the output, including reasoning.
        output: u64,
        /// Input tokens read from a prompt cache.
        cache_read: u64,
        /// Input tokens written to a prompt cache.
        cache_write: u64,
    },
    /// Duration-based audio inference.
    Audio {
        /// Provider-reported duration of the audio.
        duration: std::time::Duration,
    },
    /// Credits a vendor billed for a request (e.g. Tavily search/extract credits).
    ProviderCredits {
        /// Vendor-reported credits consumed.
        credits: u64,
    },
}

/// Rates for a model's billing unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ModelPricing {
    /// Prices per million tokens (USD), one per [`UsageAmount::Tokens`] dimension.
    Tokens {
        /// Uncached input token rate.
        input: f32,
        /// Output token rate.
        output: f32,
        /// Cache read rate, or `None` when the model has no published one.
        cache_read: Option<f32>,
        /// Cache write rate, or `None` when the model has no published one.
        cache_write: Option<f32>,
    },
    /// Price per minute of audio (USD).
    Audio {
        /// Audio minute rate.
        per_minute: f32,
    },
    /// Price per vendor credit (USD).
    ProviderCredits {
        /// Credit rate.
        per_credit: f32,
    },
}

impl ModelPricing {
    /// Reject invalid prices before changing stored pricing or usage totals.
    pub fn validate(self) -> Result<Self> {
        let valid = |rate: f32| rate.is_finite() && rate >= 0.0;
        let is_valid = match self {
            Self::Tokens {
                input,
                output,
                cache_read,
                cache_write,
            } => {
                valid(input)
                    && valid(output)
                    && cache_read.is_none_or(valid)
                    && cache_write.is_none_or(valid)
            }
            Self::Audio { per_minute } => valid(per_minute),
            Self::ProviderCredits { per_credit } => valid(per_credit),
        };
        if is_valid {
            Ok(self)
        } else {
            Err(UsageError::InvalidPricing)
        }
    }
}

/// Resolved price for one AI call, including the rates applied at record time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
    /// Rates matching the usage's billing unit.
    pub pricing: ModelPricing,
    /// Total cost (USD).
    pub total: f32,
}

impl Price {
    /// Compute cost only when the rate and usage use the same billing unit and
    /// every dimension with usage has a rate.
    pub fn compute(pricing: ModelPricing, amount: UsageAmount) -> Option<Self> {
        let total = match (pricing, amount) {
            (
                ModelPricing::Tokens {
                    input,
                    output,
                    cache_read,
                    cache_write,
                },
                UsageAmount::Tokens {
                    input: input_tokens,
                    output: output_tokens,
                    cache_read: cache_read_tokens,
                    cache_write: cache_write_tokens,
                },
            ) => {
                per_million(input_tokens, Some(input))?
                    + per_million(output_tokens, Some(output))?
                    + per_million(cache_read_tokens, cache_read)?
                    + per_million(cache_write_tokens, cache_write)?
            }
            (ModelPricing::Audio { per_minute }, UsageAmount::Audio { duration }) => {
                duration.as_secs_f64() / 60.0 * f64::from(per_minute)
            }
            (
                ModelPricing::ProviderCredits { per_credit },
                UsageAmount::ProviderCredits { credits },
            ) => credits as f64 * f64::from(per_credit),
            _ => return None,
        };
        Some(Self {
            pricing,
            total: total as f32,
        })
    }
}

/// The cost of `tokens` at a per-million `rate`. A dimension with tokens but no
/// rate cannot be priced; one with no tokens needs no rate.
fn per_million(tokens: u64, rate: Option<f32>) -> Option<f64> {
    match (tokens, rate) {
        (0, _) => Some(0.0),
        (tokens, Some(rate)) => Some(tokens as f64 / 1_000_000.0 * f64::from(rate)),
        (_, None) => None,
    }
}

/// The measured usage and resolved cost of a single AI call.
#[derive(Debug, Clone)]
pub struct Usage {
    /// The invocation's billable quantity.
    pub amount: UsageAmount,
    /// The model api id (e.g. `claude-opus-4-8`).
    pub model: String,
    /// Resolved price, or `None` when compatible pricing was unavailable.
    pub price: Option<Price>,
    /// When the call was recorded.
    pub created_at: DateTime<Utc>,
}

/// A recorded completion: who, what feature, optional entity, and the cost.
#[derive(Debug, Clone)]
pub struct CompletionUsage {
    /// The feature that performed the completion.
    pub feature: AiFeature,
    /// The user the completion was performed for (the [system user](SYSTEM_USER_ID)
    /// for background work).
    pub user: MacroUserIdStr<'static>,
    /// The entity the completion related to, if any.
    pub entity: Option<Uuid>,
    /// The agent's own API key that paid for the completion, if Macro
    /// did not. Such usage is recorded but never counted toward a quota.
    pub agent_api_key_id: Option<Uuid>,
    /// The agent session whose work made the completion, if any.
    pub agent_session_id: Option<Uuid>,
    /// The agent teammate that made the call, when it is billed to `user`
    /// (its creator), if any.
    pub agent_user_id: Option<MacroUserIdStr<'static>>,
    /// The routine run the completion was part of, if any.
    pub routine: Option<RoutineUsage>,
    /// Token/audio/credit usage and cost.
    pub cost: Usage,
}

/// Usage for a single feature, with its rolled-up dollar total.
#[derive(Debug, Clone)]
pub struct FeatureUsage {
    /// The feature.
    pub feature: AiFeature,
    /// The individual completions recorded for this feature.
    pub entries: Vec<CompletionUsage>,
    /// Total cost across `entries` (USD).
    pub total: f32,
}

/// The result of a usage query: per-feature breakdown plus a grand total.
#[derive(Debug, Clone)]
pub struct UsageSummary {
    /// Per-feature usage.
    pub entries: Vec<FeatureUsage>,
    /// Grand total cost across all features (USD).
    pub total: f32,
}

/// Default page size for [`UsageService::list_user_ledger`].
pub const DEFAULT_LEDGER_LIMIT: u32 = 100;

/// Maximum page size for [`UsageService::list_user_ledger`].
pub const MAX_LEDGER_LIMIT: u32 = 500;

/// Earliest supported UTC timestamp for [`UsageService::list_user_ledger`]
/// bounds and cursors (`1970-01-01T00:00:00Z`).
pub const LEDGER_MIN_CREATED_AT: DateTime<Utc> = DateTime::UNIX_EPOCH;

/// Latest supported UTC timestamp for [`UsageService::list_user_ledger`]
/// bounds and cursors (`9999-12-31T23:59:59.999999Z`, exact PostgreSQL
/// `timestamptz` microsecond precision within RFC 3339 4-digit UTC years).
pub const LEDGER_MAX_CREATED_AT: DateTime<Utc> =
    match DateTime::from_timestamp(253_402_300_799, 999_999_000) {
        Some(ts) => ts,
        None => unreachable!(),
    };

/// Return whether `ts` has PostgreSQL microsecond precision (no leap seconds or
/// sub-microsecond nanoseconds) and falls within
/// [`LEDGER_MIN_CREATED_AT`]..=[`LEDGER_MAX_CREATED_AT`].
pub fn is_valid_ledger_timestamp(ts: DateTime<Utc>) -> bool {
    let nanos = ts.timestamp_subsec_nanos();
    nanos < 1_000_000_000
        && nanos.is_multiple_of(1_000)
        && (LEDGER_MIN_CREATED_AT..=LEDGER_MAX_CREATED_AT).contains(&ts)
}

/// Keyset pagination cursor for [`UsageService::list_user_ledger`], identifying
/// the last returned row in `(created_at DESC, id DESC)` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsageLedgerCursor {
    /// Recording timestamp of the boundary row.
    pub created_at: DateTime<Utc>,
    /// Primary key of the boundary row.
    pub id: Uuid,
}

/// Parameters for [`UsageService::list_user_ledger`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageLedgerParams {
    /// Inclusive lower bound on `created_at`.
    pub from: Option<DateTime<Utc>>,
    /// Exclusive upper bound on `created_at`.
    pub until: Option<DateTime<Utc>>,
    /// Optional filter to one agent session (still strictly scoped to the actor).
    pub agent_session_id: Option<Uuid>,
    /// When true, return only rows counted toward quota (`count_usage = true`).
    pub counted_only: bool,
    /// Exclusive keyset cursor for fetching older pages.
    pub cursor: Option<UsageLedgerCursor>,
    /// Maximum number of entries to return (`1..=500`, default `100`).
    pub limit: u32,
}

impl Default for UsageLedgerParams {
    fn default() -> Self {
        Self {
            from: None,
            until: None,
            agent_session_id: None,
            counted_only: false,
            cursor: None,
            limit: DEFAULT_LEDGER_LIMIT,
        }
    }
}

/// Unambiguous kind of entity referenced by [`UsageLedgerEntry::entity`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum UsageEntityType {
    /// A document.
    Document,
    /// A chat conversation.
    Chat,
    /// An email thread.
    EmailThread,
    /// An agent session.
    AgentSession,
    /// A scheduled action (routine).
    ScheduledAction,
}

/// One row from the caller's AI usage ledger, with attribution and cost.
#[derive(Debug, Clone)]
pub struct UsageLedgerEntry {
    /// Unique row identifier.
    pub id: Uuid,
    /// Feature that performed the invocation.
    pub feature: AiFeature,
    /// Related entity id, if any.
    pub entity: Option<Uuid>,
    /// Agent session whose work made the invocation, if any.
    pub agent_session_id: Option<Uuid>,
    /// Agent teammate that made the invocation when billed to the caller, if any.
    pub agent_user_id: Option<MacroUserIdStr<'static>>,
    /// Routine that made the invocation, if any.
    pub routine_id: Option<Uuid>,
    /// Top-level routine the invocation rolls up to, if any.
    pub routine_root_id: Option<Uuid>,
    /// Routine run that made the invocation, if any.
    pub routine_run_id: Option<Uuid>,
    /// Program step index within the routine run, if any.
    pub routine_step: Option<u16>,
    /// Whether this invocation counted toward quota.
    pub count_usage: bool,
    /// Whether this row currently references an agent's own API key (cleared if
    /// the key is later deleted).
    pub paid_by_agent_api_key: bool,
    /// Measured usage, model, resolved price, and timestamp.
    pub cost: Usage,
}

impl UsageLedgerEntry {
    /// Return the unambiguous entity kind when [`Self::entity`] is present.
    ///
    /// Returns `None` when no entity id was recorded or when the feature can
    /// refer to multiple entity kinds (including historical unstamped
    /// `chat_rename` rows whose `agent_session_id` is absent).
    pub fn entity_type(&self) -> Option<UsageEntityType> {
        let entity_id = self.entity?;
        match self.feature {
            AiFeature::AiEditing => Some(UsageEntityType::Document),
            AiFeature::Chat => Some(UsageEntityType::Chat),
            AiFeature::ChatRename => {
                if self.agent_session_id == Some(entity_id) {
                    Some(UsageEntityType::AgentSession)
                } else {
                    None
                }
            }
            AiFeature::AgentActivitySummary => Some(UsageEntityType::AgentSession),
            AiFeature::EmailFocus | AiFeature::EmailDraftReply | AiFeature::EmailDraftReplyFree => {
                Some(UsageEntityType::EmailThread)
            }
            AiFeature::RoutineCondition => Some(UsageEntityType::ScheduledAction),
            _ => None,
        }
    }
}

/// One page of [`UsageService::list_user_ledger`] results.
#[derive(Debug, Clone)]
pub struct UsageLedgerPage {
    /// Ledger entries ordered newest first (`created_at DESC, id DESC`).
    pub entries: Vec<UsageLedgerEntry>,
    /// Cursor for the next older page, or `None` when no more rows match.
    pub next_cursor: Option<UsageLedgerCursor>,
}

/// Parameters for [`UsageService::get_usage`].
#[derive(Debug, Clone, Default)]
pub struct UsageApiParams {
    /// Inclusive lower bound on `created_at`.
    pub from: Option<DateTime<Utc>>,
    /// Exclusive upper bound on `created_at`.
    pub until: Option<DateTime<Utc>>,
    /// If empty, include all users.
    pub include_users: Vec<MacroUserIdStr<'static>>,
    /// If empty, include all features.
    pub features: Vec<AiFeature>,
}

/// A usage event handed to a [`UsageRecorder`] by an AI caller. The recorder
/// resolves pricing and persists it; callers never see the cost.
#[derive(Debug, Clone)]
pub struct UsageEvent {
    /// The feature that performed the completion.
    pub feature: AiFeature,
    /// The user the completion was performed for.
    pub user: MacroUserIdStr<'static>,
    /// The entity the completion related to, if any.
    pub entity: Option<Uuid>,
    /// The model api id.
    pub model: String,
    /// The invocation's billable quantity.
    pub amount: UsageAmount,
    /// The agent's own API key that paid for the completion, if any.
    pub agent_api_key_id: Option<Uuid>,
    /// The agent session whose work made the completion, if any.
    pub agent_session_id: Option<Uuid>,
    /// The agent teammate that made the call, if any.
    pub agent_user_id: Option<MacroUserIdStr<'static>>,
    /// The routine run the completion was part of, if any.
    pub routine: Option<RoutineUsage>,
}

/// The routine, and the run of it, a completion was made for, so a run's
/// and a routine's spend can be summed. The ids come from one trusted source
/// (the run's signed token, or the scheduler that runs it), never from a
/// caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoutineUsage {
    /// The routine.
    pub routine_id: Uuid,
    /// The top-level routine the spend rolls up to: the parent of a
    /// sub-routine, the routine itself otherwise.
    pub root_id: Uuid,
    /// The run, which a condition check shares with the run it decides.
    /// `None` for upkeep outside any run.
    pub run_id: Option<Uuid>,
    /// The program step, by index, when the call is one step's.
    pub step: Option<u16>,
}

/// The constant attributes of a logical completion (everything except the model
/// and measured usage, which are only known once the invocation runs).
///
/// Threaded into agent functions so each call site declares which feature it is
/// and who it is for.
#[derive(Debug, Clone)]
pub struct UsageContext {
    /// The feature performing the completion.
    pub feature: AiFeature,
    /// The user the completion is for.
    pub user: MacroUserIdStr<'static>,
    /// The entity the completion relates to, if any.
    pub entity: Option<Uuid>,
    /// The agent's own API key the completion runs on, when Macro is
    /// not paying for it.
    pub agent_api_key_id: Option<Uuid>,
    /// The agent session whose work the completion is part of: its turns,
    /// the tools they call, and its titles.
    pub agent_session_id: Option<Uuid>,
    /// The agent teammate that made the call, when it is billed to `user`
    /// (its creator).
    pub agent_user_id: Option<MacroUserIdStr<'static>>,
    /// The routine run the completion is part of.
    pub routine: Option<RoutineUsage>,
}

impl UsageContext {
    /// A context for a user-attributed completion.
    pub fn new(feature: AiFeature, user: MacroUserIdStr<'static>) -> Self {
        Self {
            feature,
            user,
            entity: None,
            agent_api_key_id: None,
            agent_session_id: None,
            agent_user_id: None,
            routine: None,
        }
    }

    /// A context for background/internal work with no originating end-user.
    pub fn system(feature: AiFeature) -> Self {
        Self {
            feature,
            user: SYSTEM_USER_ID.clone(),
            entity: None,
            agent_api_key_id: None,
            agent_session_id: None,
            agent_user_id: None,
            routine: None,
        }
    }

    /// Set the related entity.
    pub fn with_entity(mut self, entity: Option<Uuid>) -> Self {
        self.entity = entity;
        self
    }

    /// Set the agent session the completion is part of.
    pub fn with_agent_session(mut self, agent_session_id: Option<Uuid>) -> Self {
        self.agent_session_id = agent_session_id;
        self
    }

    /// Bill an agent teammate's call to `user` (its creator), keeping the
    /// agent that made it.
    pub fn with_agent_user(mut self, agent: MacroUserIdStr<'static>) -> Self {
        self.agent_user_id = Some(agent);
        self
    }

    /// Set the routine run the completion is part of.
    pub fn with_routine(mut self, routine: Option<RoutineUsage>) -> Self {
        self.routine = routine;
        self
    }

    /// Attribute the completion to an agent's own API key. Only for calls
    /// that actually authenticate with that key: the usage is not counted
    /// toward the user's Macro allowance.
    pub fn with_agent_api_key(mut self, agent_api_key_id: Uuid) -> Self {
        self.agent_api_key_id = Some(agent_api_key_id);
        self
    }

    /// Build a [`UsageEvent`] from this context plus a completion's model and
    /// measured usage. Token callers normalize their provider's counters into
    /// disjoint [`UsageAmount::Tokens`] dimensions first.
    pub fn into_event(self, model: String, amount: UsageAmount) -> UsageEvent {
        UsageEvent {
            feature: self.feature,
            user: self.user,
            entity: self.entity,
            model,
            amount,
            agent_api_key_id: self.agent_api_key_id,
            agent_session_id: self.agent_session_id,
            agent_user_id: self.agent_user_id,
            routine: self.routine,
        }
    }

    /// Build a duration-based event without representing audio as tokens.
    pub fn into_audio_event(self, model: String, duration: std::time::Duration) -> UsageEvent {
        UsageEvent {
            feature: self.feature,
            user: self.user,
            entity: self.entity,
            model,
            amount: UsageAmount::Audio { duration },
            agent_api_key_id: self.agent_api_key_id,
            agent_session_id: self.agent_session_id,
            agent_user_id: self.agent_user_id,
            routine: self.routine,
        }
    }

    /// Build a credit-based event for a vendor that bills in its own credits.
    pub fn into_provider_credits_event(self, model: String, credits: u64) -> UsageEvent {
        UsageEvent {
            feature: self.feature,
            user: self.user,
            entity: self.entity,
            model,
            amount: UsageAmount::ProviderCredits { credits },
            agent_api_key_id: self.agent_api_key_id,
            agent_session_id: self.agent_session_id,
            agent_user_id: self.agent_user_id,
            routine: self.routine,
        }
    }
}

/// Errors raised by the cost crate.
#[derive(Debug, Error)]
pub enum UsageError {
    /// The actor cannot administer AI usage or pricing.
    #[error("admin access required")]
    Forbidden,
    /// A rate was negative or non-finite.
    #[error("prices must be finite and non-negative")]
    InvalidPricing,
    /// A ledger query parameter was invalid.
    #[error("{0}")]
    InvalidLedgerQuery(&'static str),
    /// A database error.
    #[error("database error: {0}")]
    Db(rootcause::Report),
    /// Any other error.
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

/// Convenience result alias for the crate.
pub type Result<T> = std::result::Result<T, UsageError>;

/// Outbound storage port.
pub trait UsageRepo: Send + Sync + 'static {
    /// Persist a completion row with its domain-computed quota counting decision.
    fn insert_usage(
        &self,
        usage: &CompletionUsage,
        count_usage: bool,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Fetch the current rate for a model's billing unit, if any.
    fn get_pricing(&self, model: &str)
    -> impl Future<Output = Result<Option<ModelPricing>>> + Send;

    /// Upsert the pricing for a model and recompute the `total` of every
    /// existing `ai_usage` row for that model, preserving its `count_usage` decision.
    fn set_pricing(
        &self,
        model: &str,
        pricing: ModelPricing,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Query recorded completions matching `params`.
    fn query_usage(
        &self,
        params: &UsageApiParams,
    ) -> impl Future<Output = Result<Vec<CompletionUsage>>> + Send;

    /// Query up to `fetch_limit` ledger rows strictly scoped to `user`,
    /// ordered newest first (`created_at DESC, id DESC`).
    fn query_user_ledger(
        &self,
        user: &MacroUserIdStr<'_>,
        params: &UsageLedgerParams,
        fetch_limit: u32,
    ) -> impl Future<Output = Result<Vec<UsageLedgerEntry>>> + Send;
}

/// The analytics recording port used by the agent crate. Recording is best-effort:
/// a failure must never propagate into the originating call, so the method is
/// infallible and fire-and-forget. This is NOT financial admission or evidence;
/// activated traffic also requires the separate [`FinancialUsage`] capability.
pub trait UsageRecorder: Send + Sync {
    /// Optional observational capability. Producers must explicitly scope each
    /// operation and await per-attempt evidence; aggregate `record` is not coverage.
    fn tracking(&self) -> Option<std::sync::Arc<dyn super::tracking::UsageTracking>> {
        None
    }

    /// Record one completion round-trip.
    fn record(&self, event: UsageEvent);
}

/// A [`UsageRecorder`] that drops every event. Used at call sites that cannot
/// (or should not) record, mirroring the `NoOp*` adapters used elsewhere.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoOpUsageRecorder;

impl UsageRecorder for NoOpUsageRecorder {
    fn record(&self, _event: UsageEvent) {}
}

/// Boxed, awaited financial operation. Explicit boxing keeps financial capabilities
/// object-safe without changing the existing `Arc<dyn UsageRecorder>` plumbing.
pub type FinancialFuture<'a, T> = Pin<Box<dyn Future<Output = FinancialResult<T>> + Send + 'a>>;

/// Owning-domain financial rate port. Implementations resolve immutable snapshots
/// by actual provider AND model at occurrence time, before funding authorization.
/// Unknown/unsupported rates fail closed; [`UsageRepo::get_pricing`] and mutable
/// bare-model analytics prices must never implement this contract as a fallback.
pub trait FinancialRateResolver: Send + Sync {
    /// Resolve a version once and pin it for the invocation's entire lifetime.
    /// An existing invocation replay uses its recorded snapshot, not a fresh lookup.
    fn resolve(
        &self,
        model: ProviderModel,
        occurred_at: DateTime<Utc>,
    ) -> FinancialFuture<'_, RateSnapshot>;
}

/// Capability implemented by the funding owner and injected at composition roots.
/// `ai_usage` neither imports billing adapters nor depends on `ai_billing`.
pub trait InvocationFunding: Send + Sync {
    /// Durably authorize bounded execution against the resolved immutable rate.
    /// Serialize shared funding, capture policy/payer/period/settings and reserve
    /// capacity before returning. Denial is an error, never a zero-budget approval.
    /// Replay is keyed by invocation ID: identical requests return the original
    /// authorization, even after settings change; conflicting requests fail visibly.
    fn authorize(
        &self,
        request: BeginInvocation,
        rate: RateSnapshot,
    ) -> FinancialFuture<'_, FundingAuthorization>;

    /// Idempotently reconcile evidence with its captured authorization. Acknowledgement
    /// means durable handoff, not necessarily completed allocation or collection.
    /// Missing/unpriced evidence stays unresolved. Unavoidable usage beyond authorized
    /// funding must not become unauthorized customer debt. Never reauthorize history
    /// from the current toggle or consume both prepaid and postpaid for the same amount.
    fn finalize(&self, invocation: InvocationRecord) -> FinancialFuture<'_, ()>;
}

/// Awaited financial lifecycle, separate from best-effort analytics. Implementations
/// persist begin before execution, resolve immutable rates before asking the injected
/// funding capability for authorization, and make the cross-domain handoff replayable.
/// These are trusted service ports, not unauthenticated customer query endpoints.
pub trait FinancialUsage: Send + Sync {
    /// Return only after begin, pinned rates and funding authorization are durable.
    /// Only an inserted admission permits a new provider attempt. A replay may follow
    /// lost acknowledgement after execution and must not execute the provider again.
    /// Errors (including unavailable rates/capabilities) never permit billable execution.
    fn begin(
        &self,
        request: BeginInvocation,
    ) -> FinancialFuture<'_, Recorded<AuthorizedInvocation>>;

    /// Persist evidence regardless of provider success/failure/cancellation. Identical
    /// replays acknowledge the original result; changed evidence raises a replay conflict.
    /// Acknowledgement guarantees durable evidence and discoverable funding handoff;
    /// implementations must not lose work between the usage and funding domains.
    fn finalize(
        &self,
        evidence: FinalizeInvocation,
    ) -> FinancialFuture<'_, Recorded<InvocationRecord>>;

    /// Query the original admission and evidence. Unknown identity is `None`, not zero usage.
    fn get(&self, invocation_id: InvocationId) -> FinancialFuture<'_, Option<InvocationRecord>>;

    /// Discover interrupted, unpriced and unresolved work for restart-safe reconciliation.
    fn pending(&self, query: PendingInvocations) -> FinancialFuture<'_, Vec<InvocationRecord>>;
}

/// Query, ledger, and pricing port, implemented by the domain service and
/// consumed by the inbound axum router.
pub trait UsageService: Send + Sync + 'static {
    /// Summarize recorded usage matching `params`. Admin only.
    fn get_usage(
        &self,
        actor: MacroUserIdStr<'static>,
        params: UsageApiParams,
    ) -> impl Future<Output = Result<UsageSummary>> + Send;

    /// Set the pricing for a model and recompute all of its recorded rows. Admin only.
    fn set_pricing(
        &self,
        actor: MacroUserIdStr<'static>,
        model: String,
        pricing: ModelPricing,
    ) -> impl Future<Output = Result<()>> + Send;

    /// List one page of the authenticated actor's own AI usage ledger.
    fn list_user_ledger(
        &self,
        actor: MacroUserIdStr<'static>,
        params: UsageLedgerParams,
    ) -> impl Future<Output = Result<UsageLedgerPage>> + Send;
}
