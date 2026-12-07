//! What a provider attempt's response says about how it was served: the tier
//! it ran at and why it missed the provider's prompt cache. Diagnostics only:
//! nothing here is usage, prices anything, or is read back by billing.

#[cfg(test)]
mod test;

/// The diagnostics of one provider attempt, stored with its observation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallDiagnostics {
    /// The tier or speed the provider says it served the call at.
    pub service_tier: Option<ServiceTier>,
    /// How the call used the provider's prompt cache, when it reported usage.
    pub prompt_cache: Option<PromptCacheDiagnosis>,
}

/// How one call used the provider's prompt cache, and why it missed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptCacheDiagnosis {
    /// Whether the call read back what the previous call of its session left.
    pub outcome: PromptCacheOutcome,
    /// The provider's own diagnosis, from providers that give one.
    pub provider_reason: Option<ProviderCacheMiss>,
    /// What changed since the previous call of the session, on a miss.
    pub derived_reason: Option<DerivedCacheMiss>,
    /// The agent loop's name for the system prompt section whose hash
    /// changed (`memory`, `session_note`), when one did.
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

/// The tier or speed a provider reports it served a call at, in its words.
#[derive(Debug, Clone, PartialEq, Eq, strum::Display, strum::EnumString)]
#[strum(serialize_all = "snake_case")]
pub enum ServiceTier {
    /// The provider's default tier (`default` at OpenAI, `standard` elsewhere).
    #[strum(to_string = "standard", serialize = "default")]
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
    /// A tier this code doesn't know yet, as the provider named it.
    #[strum(default)]
    Unknown(String),
}

/// A provider's own reason for a prompt cache miss: OpenAI Responses'
/// `prompt_cache_diagnostics` and Anthropic's `diagnostics.cache_miss_reason`,
/// which share most of their vocabulary.
#[derive(Debug, Clone, PartialEq, Eq, strum::Display, strum::EnumString)]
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
    #[strum(
        to_string = "comparison_not_found",
        serialize = "comparison_response_not_found",
        serialize = "previous_message_not_found"
    )]
    ComparisonNotFound,
    /// The provider could not compare the calls.
    Unavailable,
    /// Anthropic: the comparison had not finished when the response began.
    Pending,
    /// A reason this code doesn't know yet, as the provider named it.
    #[strum(default)]
    Unknown(String),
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
    /// Nothing the request controls changed: the provider routed the call
    /// elsewhere, evicted the entry, or let it expire.
    Unexplained,
}
