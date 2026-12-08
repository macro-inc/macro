//! What a provider attempt's response says about how it was served: the tier
//! it ran at and why it missed the provider's prompt cache. Diagnostics only:
//! nothing here is usage, prices anything, or is read back by billing.
//!
//! Every emitted value comes from a closed vocabulary (`"unknown"` for
//! unrecognized provider strings), so arbitrary provider-supplied text never
//! enters traces or durable storage.

#[cfg(test)]
mod test;

use std::str::FromStr;

/// The diagnostics of one provider attempt, stored with its observation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CallDiagnostics {
    /// The tier or speed the provider says it served the call at.
    pub service_tier: Option<ServiceTier>,
    /// How the call used the provider's prompt cache, when it reported usage.
    pub prompt_cache: Option<PromptCacheDiagnosis>,
}

/// How one call used the provider's prompt cache, and why it missed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PromptCacheDiagnosis {
    /// Whether the call read back what the previous call of its session left.
    pub outcome: PromptCacheOutcome,
    /// The provider's own diagnosis, from official endpoints that give one.
    pub provider_reason: Option<ProviderCacheMiss>,
    /// What changed since the previous call of the session, on a miss.
    pub derived_reason: Option<DerivedCacheMiss>,
    /// The agent loop's name for the system prompt section whose hash
    /// changed (`memory`, `session_note`), emitted only when
    /// `derived_reason == Some(DerivedCacheMiss::SystemChanged)`.
    pub changed_section: Option<&'static str>,
}

/// Whether a call read its prompt prefix back from the provider's cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display, strum::EnumString)]
#[strum(serialize_all = "snake_case")]
pub enum PromptCacheOutcome {
    /// It read back the previous call's prompt, or nearly all of it.
    Hit,
    /// It read back part of the previous call's prompt.
    PartialMiss,
    /// It read nothing from the cache.
    Miss,
}

impl PromptCacheOutcome {
    /// Closed snake_case label for spans and storage.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hit => "hit",
            Self::PartialMiss => "partial_miss",
            Self::Miss => "miss",
        }
    }
}

/// The tier or speed a provider reports it served a call at, normalized into a
/// closed vocabulary. Unrecognized values collapse to [`Self::Unknown`]
/// (`"unknown"`) so provider-supplied strings are never persisted verbatim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
#[strum(serialize_all = "snake_case")]
pub enum ServiceTier {
    /// The provider's default tier (`default` at OpenAI, `standard` elsewhere).
    Standard,
    /// OpenAI priority processing.
    Priority,
    /// OpenAI flex processing.
    Flex,
    /// OpenAI scale tier.
    Scale,
    /// Anthropic fast mode.
    Fast,
    /// OpenAI ultrafast.
    Ultrafast,
    /// Any tier this code does not recognize; emitted as `"unknown"`.
    Unknown,
}

impl ServiceTier {
    /// Closed snake_case label for spans and storage.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Priority => "priority",
            Self::Flex => "flex",
            Self::Scale => "scale",
            Self::Fast => "fast",
            Self::Ultrafast => "ultrafast",
            Self::Unknown => "unknown",
        }
    }
}

impl FromStr for ServiceTier {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.is_empty() {
            return Err(());
        }
        Ok(match value {
            "standard" | "default" => Self::Standard,
            "priority" => Self::Priority,
            "flex" => Self::Flex,
            "scale" => Self::Scale,
            "fast" => Self::Fast,
            "ultrafast" => Self::Ultrafast,
            _ => Self::Unknown,
        })
    }
}

/// A provider's own reason for a prompt cache miss: OpenAI Responses'
/// `prompt_cache_diagnostics` and Anthropic's `diagnostics.cache_miss_reason`,
/// normalized into a closed vocabulary. Unrecognized values collapse to
/// [`Self::Unknown`] (`"unknown"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
#[strum(serialize_all = "snake_case")]
pub enum ProviderCacheMiss {
    /// Another model served the call.
    ModelChanged,
    /// OpenAI: the `prompt_cache_key` changed.
    PromptCacheKeyChanged,
    /// OpenAI: the service tier changed.
    ServiceTierChanged,
    /// The tool definitions changed.
    ToolsChanged,
    /// OpenAI: the output format or its schema changed.
    TextFormatChanged,
    /// OpenAI: the reasoning effort changed.
    ReasoningEffortChanged,
    /// OpenAI: the verbosity changed.
    VerbosityChanged,
    /// OpenAI: compaction replaced earlier conversation content.
    ContextCompacted,
    /// OpenAI: earlier input changed.
    InputChanged,
    /// Anthropic: the system prompt changed.
    SystemChanged,
    /// Anthropic: an earlier message was altered, reordered or removed.
    MessagesChanged,
    /// The provider had no record of the previous call to compare with.
    ComparisonNotFound,
    /// The provider could not compare the calls.
    Unavailable,
    /// Anthropic: the comparison had not finished when the response began.
    Pending,
    /// Any reason this code does not recognize; emitted as `"unknown"`.
    Unknown,
}

impl ProviderCacheMiss {
    /// Closed snake_case label for spans and storage.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ModelChanged => "model_changed",
            Self::PromptCacheKeyChanged => "prompt_cache_key_changed",
            Self::ServiceTierChanged => "service_tier_changed",
            Self::ToolsChanged => "tools_changed",
            Self::TextFormatChanged => "text_format_changed",
            Self::ReasoningEffortChanged => "reasoning_effort_changed",
            Self::VerbosityChanged => "verbosity_changed",
            Self::ContextCompacted => "context_compacted",
            Self::InputChanged => "input_changed",
            Self::SystemChanged => "system_changed",
            Self::MessagesChanged => "messages_changed",
            Self::ComparisonNotFound => "comparison_not_found",
            Self::Unavailable => "unavailable",
            Self::Pending => "pending",
            Self::Unknown => "unknown",
        }
    }
}

impl FromStr for ProviderCacheMiss {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.is_empty() {
            return Err(());
        }
        Ok(match value {
            "model_changed" => Self::ModelChanged,
            "prompt_cache_key_changed" => Self::PromptCacheKeyChanged,
            "service_tier_changed" => Self::ServiceTierChanged,
            "tools_changed" => Self::ToolsChanged,
            "text_format_changed" => Self::TextFormatChanged,
            "reasoning_effort_changed" => Self::ReasoningEffortChanged,
            "verbosity_changed" => Self::VerbosityChanged,
            "context_compacted" => Self::ContextCompacted,
            "input_changed" => Self::InputChanged,
            "system_changed" => Self::SystemChanged,
            "messages_changed" => Self::MessagesChanged,
            "comparison_not_found"
            | "comparison_response_not_found"
            | "previous_message_not_found" => Self::ComparisonNotFound,
            "unavailable" => Self::Unavailable,
            "pending" => Self::Pending,
            _ => Self::Unknown,
        })
    }
}

/// What changed since the previous call of the same session, worked out by
/// Macro for every provider, in the order a provider's cache prefix reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display, strum::EnumString)]
#[strum(serialize_all = "snake_case")]
pub enum DerivedCacheMiss {
    /// The session had no earlier call (in this process) to compare with.
    FirstCall,
    /// Another model.
    ModelChanged,
    /// Another service tier or speed.
    ServiceTierChanged,
    /// Another reasoning effort.
    ReasoningEffortChanged,
    /// Other tool definitions.
    ToolsChanged,
    /// Another system prompt.
    SystemChanged,
    /// The conversation sent before is no longer a prefix of this one.
    HistoryChanged,
    /// No request-side change was detected (e.g. provider routing, eviction,
    /// or cache TTL).
    Unexplained,
}

impl DerivedCacheMiss {
    /// Closed snake_case label for spans and storage.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FirstCall => "first_call",
            Self::ModelChanged => "model_changed",
            Self::ServiceTierChanged => "service_tier_changed",
            Self::ReasoningEffortChanged => "reasoning_effort_changed",
            Self::ToolsChanged => "tools_changed",
            Self::SystemChanged => "system_changed",
            Self::HistoryChanged => "history_changed",
            Self::Unexplained => "unexplained",
        }
    }
}
