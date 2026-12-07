//! The provider port. Everything provider-independent (bounds, source checks,
//! compaction, cache, admission, errors) stays in the service.
use std::future::Future;

use macro_user_id::user_id::MacroUserIdStr;
use model_user::Language;

/// Identifies a translator's output for cache keys and telemetry.
#[derive(Clone, Copy, Debug)]
pub struct TranslatorIdentity {
    /// Provider model, recorded on `translate.segments`.
    pub model: &'static str,
    /// Changes whenever the provider's instructions or reply parsing change.
    pub version: &'static str,
}

/// One block's result.
#[derive(Debug, PartialEq)]
pub enum TranslatedBlock {
    /// Compact inline HTML in the target language, keeping every index.
    Translated {
        /// The translation.
        html: String,
        /// Source language, when the provider reports one.
        detected_language: Option<String>,
    },
    /// Already entirely in the target language.
    AlreadyInTarget {
        /// Source language, when the provider reports one.
        detected_language: Option<String>,
    },
}

/// Translates blocks of compact inline HTML: text, `b`/`strong`/`i`/`em`/`s`/
/// `del`/`strike`/`u`, `<a i='N'>label</a>` and empty `<x i='N'/>` placeholders,
/// no other attribute. A provider that takes HTML and reports the detected
/// source language per block maps onto this directly.
pub trait Translator: Send + Sync {
    /// Model and version, part of every cache key.
    const IDENTITY: TranslatorIdentity;
    /// Translate `blocks` into `target`. `Ok(None)` is an unusable reply, which
    /// the service retries once; otherwise one result per block, in order.
    fn translate(
        &self,
        user: MacroUserIdStr<'static>,
        blocks: &[String],
        target: Language,
    ) -> impl Future<Output = Result<Option<Vec<TranslatedBlock>>, Self::Err>> + Send;
    /// Provider error.
    type Err: std::error::Error + Send + Sync + 'static;
}
