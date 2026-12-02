use crate::InputError;

// Build-generated content hash, not runtime configuration or a caller-supplied label.
/// Hash of the prompt templates.
pub const PROMPT_VERSION: &str = env!("UNIVERSAL_INPUT_PROMPT_VERSION");
/// Hash of the prompts and the family's sources.
pub const RECIPE_VERSION: &str = env!("UNIVERSAL_INPUT_RECIPE_VERSION");

/// Why an extraction failed, recorded on the span.
#[allow(missing_docs)]
pub enum ExtractionFailure {
    Timeout,
    Transport,
    RateLimited,
    HttpStatus,
    InvalidEnvelope,
    ProviderRejected,
    Truncated,
    MissingField,
    InvalidField,
    Uncertain,
    Ungrounded,
    IncompleteBody,
    OverlappingFields,
}

impl ExtractionFailure {
    fn label(&self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Transport => "transport",
            Self::RateLimited => "rate_limited",
            Self::HttpStatus => "http_status",
            Self::InvalidEnvelope => "invalid_envelope",
            Self::ProviderRejected => "provider_rejected",
            Self::Truncated => "truncated",
            Self::MissingField => "missing_field",
            Self::InvalidField => "invalid_field",
            Self::Uncertain => "uncertain",
            Self::Ungrounded => "ungrounded",
            Self::IncompleteBody => "incomplete_body",
            Self::OverlappingFields => "overlapping_fields",
        }
    }
}

/// Records why the provider failed and keeps the kind the failover reports:
/// no answer in time, a rate limit, an unreachable provider, or an answer that
/// could not be used.
pub fn extraction_failure(reason: ExtractionFailure) -> InputError {
    tracing::Span::current().record("input.failure", reason.label());
    match reason {
        ExtractionFailure::Timeout => InputError::Timeout,
        ExtractionFailure::RateLimited => InputError::RateLimited,
        ExtractionFailure::Transport | ExtractionFailure::HttpStatus => InputError::Unavailable,
        ExtractionFailure::InvalidEnvelope
        | ExtractionFailure::ProviderRejected
        | ExtractionFailure::Truncated
        | ExtractionFailure::MissingField
        | ExtractionFailure::InvalidField
        | ExtractionFailure::Uncertain
        | ExtractionFailure::Ungrounded
        | ExtractionFailure::IncompleteBody
        | ExtractionFailure::OverlappingFields => InputError::Extraction,
    }
}
