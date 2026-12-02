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

/// Records `reason` on the current span and returns the extraction error.
pub fn extraction_failure(reason: ExtractionFailure) -> InputError {
    tracing::Span::current().record("input.failure", reason.label());
    InputError::Extraction
}
