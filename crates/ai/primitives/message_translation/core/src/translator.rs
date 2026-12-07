//! The provider port. Everything provider-independent (access, loading,
//! cache, masking, retries, errors) stays in the service.
use std::future::Future;

use macro_user_id::user_id::MacroUserIdStr;
use model_user::Language;

use super::service::ContentFormat;

/// Identifies a translator's output for cache keys and telemetry.
#[derive(Clone, Copy, Debug)]
pub struct TranslatorIdentity {
    /// Provider model, recorded on `translation.translate`.
    pub model: &'static str,
    /// Changes whenever the provider's instructions or reply parsing change.
    pub version: &'static str,
}

/// One part's result.
#[derive(Debug, PartialEq)]
pub enum TranslatedPart {
    /// The part in the target language, in the same format.
    Translated(String),
    /// Already entirely in the target language.
    AlreadyInTarget,
}

/// Translates one masked part: Markdown or HTML in which everything that must
/// not change is a `<ZQxxxx/>` key and HTML elements carry only a `k`
/// attribute. Each part is one provider request; the service runs and retries
/// parts, and the masker checks them.
pub trait Translator: Send + Sync {
    /// Model and version, part of every cache key.
    const IDENTITY: TranslatorIdentity;
    /// Translate `part` into `target`. `Ok(None)` is an unusable reply, which
    /// the service retries once.
    fn translate(
        &self,
        user: MacroUserIdStr<'static>,
        part: &str,
        format: ContentFormat,
        target: Language,
    ) -> impl Future<Output = Result<Option<TranslatedPart>, Self::Err>> + Send;
    /// Provider error.
    type Err: std::error::Error + Send + Sync + 'static;
}
