use std::{str::FromStr, sync::Arc, time::Instant};

use macro_user_id::user_id::MacroUserIdStr;
use model_user::Language;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use utoipa::ToSchema;
use uuid::Uuid;

use super::translator::{TranslatedPart, Translator};

/// Change this whenever preparation, splitting or rebuild rules change.
pub const PREPARATION_VERSION: &str = "3";
/// Characters per provider request; a larger block goes alone.
const MAX_PART_CHARACTERS: usize = 12_000;
/// Parts per message, so one long email cannot fan out without bound.
const MAX_PARTS: usize = 12;
const MAX_CONCURRENT_MODEL_CALLS: usize = 4;

/// The message whose currently accessible content is being translated.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum TranslationMessage {
    /// A channel message, including a channel thread reply.
    Channel {
        /// Persisted message identifier.
        id: Uuid,
    },
    /// One email, not an entire thread.
    Email {
        /// Persisted email identifier.
        id: Uuid,
    },
}

impl TranslationMessage {
    /// Persisted identifier used for access checks and scoped cache identity.
    pub fn id(&self) -> Uuid {
        match self {
            Self::Channel { id } | Self::Email { id } => *id,
        }
    }

    /// Stable message kind for telemetry and cache separation.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Channel { .. } => "channel",
            Self::Email { .. } => "email",
        }
    }
}

/// Translate one stored message; the client sends no content.
#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TranslateRequest {
    /// Source message, authorized afresh even when cached.
    pub message: TranslationMessage,
    /// App locale code, such as `fr` or `zh-Hant`.
    pub target_language: String,
}

/// The stored representation a message is translated from and rendered as.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ContentFormat {
    /// Message Markdown with the app's mention and link tags.
    Markdown,
    /// Sanitized email HTML.
    Html,
}

impl ContentFormat {
    fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Html => "html",
        }
    }
}

/// The translated message, in the format it is stored and rendered in.
#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TranslateResponse {
    /// True when nothing needed translating; `content` is then null.
    pub already_in_target: bool,
    /// The format of `content`.
    pub format: ContentFormat,
    /// The translated Markdown or sanitized HTML.
    pub content: Option<String>,
}

/// A message's stored content, read after current access succeeds.
#[derive(Debug)]
pub struct StoredContent {
    /// Markdown for channel messages and Macro-authored or plain-text emails, HTML otherwise.
    pub format: ContentFormat,
    /// The stored content.
    pub content: String,
}

/// Reads stored content only after current message access succeeds.
#[async_trait::async_trait]
pub trait TranslationSource: Send + Sync {
    /// Return the content to translate; reject missing or deleted messages.
    async fn load(
        &self,
        user: MacroUserIdStr<'static>,
        message: &TranslationMessage,
    ) -> Result<StoredContent, TranslationError>;
}

/// What a message's content is to the masker; each has one fixed protection set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskFormat {
    /// Channel Markdown.
    Markdown,
    /// Macro-authored or plain-text email Markdown (`>` quotes and the `--`
    /// signature are kept too).
    EmailMarkdown,
    /// A sanitized email body.
    EmailHtml,
}

/// The restored content, or the parts whose replies changed more than text.
#[derive(Debug, PartialEq, Eq)]
pub enum Unmasked {
    /// Every part passed; masked content and attributes are restored.
    Content(String),
    /// Indexes of the parts that failed the check.
    FailedParts(Vec<usize>),
}

/// Keeps what a model must not change out of its parts (`<ZQxxxx/>` keys,
/// `k` attributes) and restores it after checking that only text changed.
/// Stateless: unmask masks the original again.
#[async_trait::async_trait]
pub trait TextMasking: Send + Sync {
    /// The parts to translate, split at top-level blocks within `max_part_chars`.
    async fn mask(
        &self,
        format: MaskFormat,
        content: &str,
        max_part_chars: usize,
    ) -> Result<Vec<String>, TranslationError>;
    /// Check one reply per part against the original and restore it.
    async fn unmask(
        &self,
        format: MaskFormat,
        content: &str,
        replies: &[String],
        max_part_chars: usize,
    ) -> Result<Unmasked, TranslationError>;
}

/// The flag key the web client and this service share.
pub const TRANSLATION_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_MESSAGE_TRANSLATION;

/// Whether translation is turned on for a user. Fails closed: an adapter
/// answers `false` when it cannot tell.
#[async_trait::async_trait]
pub trait TranslationRollout: Send + Sync {
    /// True only when [`TRANSLATION_FLAG`] is on for `user`.
    async fn enabled(&self, user: &MacroUserIdStr<'static>) -> bool;
}

/// A cache of whole-message translations. Keys are opaque SHA-256 digests.
pub trait TranslationCache: Send + Sync {
    /// Cache lookup, including an absent result.
    fn get(
        &self,
        key: &str,
    ) -> impl std::future::Future<Output = Result<Option<String>, Self::Err>> + Send;
    /// Persist a translation with an expiry chosen by the adapter.
    fn put(
        &self,
        key: &str,
        value: &str,
    ) -> impl std::future::Future<Output = Result<(), Self::Err>> + Send;
    /// Infrastructure error.
    type Err: std::error::Error + Send + Sync + 'static;
}

/// Failures exposed without source, prompt, or response content.
#[derive(Debug, thiserror::Error)]
pub enum TranslationError {
    /// Translation is turned off for this user; reported as not found.
    #[error("translation not available")]
    Disabled,
    /// Invalid locale or request.
    #[error("invalid translation request")]
    InvalidRequest,
    /// Missing, deleted, or inaccessible source message.
    #[error("translation source not found")]
    NotFound,
    /// The owning source service is unavailable.
    #[error("translation source unavailable")]
    Source,
    /// The message is longer than one translation may be.
    #[error("message too long to translate")]
    TooLong,
    /// The masking service is unavailable; nothing is translated without it.
    #[error("translation preparation unavailable")]
    Preparation,
    /// Provider failure, or a reply that stayed invalid after a retry.
    #[error("translation provider failed")]
    Provider,
}

/// Authorized whole-message translation: cache, masking, parts, retries.
pub struct TranslationService<C, T> {
    cache: C,
    translator: T,
    source: Arc<dyn TranslationSource>,
    masking: Arc<dyn TextMasking>,
    rollout: Arc<dyn TranslationRollout>,
    model_slots: Semaphore,
}

impl<C: TranslationCache, T: Translator> TranslationService<C, T> {
    /// Bind the cache, translator, source reader, masker and rollout gate.
    pub fn new(
        cache: C,
        translator: T,
        source: Arc<dyn TranslationSource>,
        masking: Arc<dyn TextMasking>,
        rollout: Arc<dyn TranslationRollout>,
    ) -> Self {
        Self {
            cache,
            translator,
            source,
            masking,
            rollout,
            model_slots: Semaphore::new(MAX_CONCURRENT_MODEL_CALLS),
        }
    }

    /// Check the rollout first, then authorize and answer from the cache or
    /// translate the stored content. Off is an ordinary answer, not an error
    /// on the span.
    pub async fn translate(
        &self,
        user: MacroUserIdStr<'static>,
        request: TranslateRequest,
    ) -> Result<TranslateResponse, TranslationError> {
        if !self.rollout.enabled(&user).await {
            return Err(TranslationError::Disabled);
        }
        self.translate_enabled(user, request).await
    }

    #[tracing::instrument(name = "translation.translate", skip_all, err, fields(
        message_type = request.message.kind(),
        message_id = %request.message.id(),
        target_language = tracing::field::Empty,
        model = T::IDENTITY.model,
        format = tracing::field::Empty,
        cache_hit = tracing::field::Empty,
        part_count = tracing::field::Empty,
        characters_before = tracing::field::Empty,
        characters_after = tracing::field::Empty,
        placeholder_count = tracing::field::Empty,
        provider_latency_ms = tracing::field::Empty,
        retries = tracing::field::Empty,
        outcome = tracing::field::Empty,
    ))]
    async fn translate_enabled(
        &self,
        user: MacroUserIdStr<'static>,
        request: TranslateRequest,
    ) -> Result<TranslateResponse, TranslationError> {
        let span = tracing::Span::current();
        let language = Language::from_str(&request.target_language)
            .map_err(|_| TranslationError::InvalidRequest)?;
        span.record("target_language", language.as_str());
        let stored = self.source.load(user.clone(), &request.message).await?;
        span.record("format", stored.format.as_str());
        let key = cache_key::<T>(&request.message, &stored, language);
        // A cache outage costs a provider call, never the translation.
        let cached = self
            .cache
            .get(&key)
            .await
            .inspect_err(|error| tracing::warn!(error = ?error, "translation cache read failed"))
            .ok()
            .flatten()
            .and_then(|value| serde_json::from_str::<TranslateResponse>(&value).ok());
        span.record("cache_hit", cached.is_some());
        if let Some(response) = cached {
            span.record("outcome", outcome_name(&response));
            return Ok(response);
        }

        let format = match (stored.format, &request.message) {
            (ContentFormat::Html, _) => MaskFormat::EmailHtml,
            (ContentFormat::Markdown, TranslationMessage::Email { .. }) => {
                MaskFormat::EmailMarkdown
            }
            (ContentFormat::Markdown, TranslationMessage::Channel { .. }) => MaskFormat::Markdown,
        };
        let parts = self
            .masking
            .mask(format, &stored.content, MAX_PART_CHARACTERS)
            .await?;
        let letters: Vec<bool> = parts.iter().map(|part| has_letters(part)).collect();
        span.record("part_count", parts.len() as i64);
        span.record("characters_before", stored.content.chars().count() as i64);
        span.record(
            "characters_after",
            parts
                .iter()
                .zip(&letters)
                .filter(|(_, letters)| **letters)
                .map(|(part, _)| part.chars().count())
                .sum::<usize>() as i64,
        );
        span.record(
            "placeholder_count",
            parts
                .iter()
                .map(|part| part.matches("<ZQ").count())
                .sum::<usize>() as i64,
        );
        // A block over the budget goes alone, up to a hard cap per call.
        if parts.len() > MAX_PARTS
            || parts
                .iter()
                .zip(&letters)
                .any(|(part, letters)| *letters && part.chars().count() > MAX_PART_CHARACTERS * 2)
        {
            span.record("outcome", "too_long");
            return Err(TranslationError::TooLong);
        }

        let started = Instant::now();
        let result = self
            .translate_parts(&user, &parts, &letters, format, &stored, language)
            .await;
        span.record("provider_latency_ms", started.elapsed().as_millis() as i64);
        let (content, retries) = result.inspect_err(|_| {
            span.record("outcome", "failed");
        })?;
        span.record("retries", retries as i64);
        let response = TranslateResponse {
            already_in_target: content.is_none(),
            format: stored.format,
            content: content.map(|content| match stored.format {
                ContentFormat::Html => email_utils::sanitizer::sanitize_html_fragment(&content),
                ContentFormat::Markdown => content,
            }),
        };
        span.record("outcome", outcome_name(&response));
        // The translation is paid for; a failed write only costs a later call.
        if let Ok(value) = serde_json::to_string(&response) {
            let _ = self.cache.put(&key, &value).await.inspect_err(
                |error| tracing::warn!(error = ?error, "translation cache write failed"),
            );
        }
        Ok(response)
    }

    /// Translates every part (the first that fails twice cancels the rest),
    /// unmasks, and translates parts that fail the check once more. Returns the
    /// restored content (`None` when every part is already in the target
    /// language) and the number of retries.
    async fn translate_parts(
        &self,
        user: &MacroUserIdStr<'static>,
        parts: &[String],
        letters: &[bool],
        format: MaskFormat,
        stored: &StoredContent,
        language: Language,
    ) -> Result<(Option<String>, usize), TranslationError> {
        let translate = |index: usize| {
            self.translate_part(user, &parts[index], letters[index], stored.format, language)
        };
        let results = futures::future::try_join_all((0..parts.len()).map(translate)).await?;
        let mut retries = results.iter().filter(|(_, retried)| *retried).count();
        if results.iter().all(|(reply, _)| reply.is_none()) {
            return Ok((None, retries));
        }
        // An unchanged part restores to the original.
        let mut replies: Vec<String> = results
            .into_iter()
            .zip(parts)
            .map(|((reply, _), part)| reply.unwrap_or_else(|| part.clone()))
            .collect();
        let failed = match self
            .masking
            .unmask(format, &stored.content, &replies, MAX_PART_CHARACTERS)
            .await?
        {
            Unmasked::Content(content) => return Ok((Some(content), retries)),
            Unmasked::FailedParts(failed) => failed,
        };
        if failed.iter().any(|index| *index >= parts.len()) {
            return Err(TranslationError::Provider);
        }
        tracing::warn!(
            failed = failed.len(),
            "translation replies failed the check"
        );
        retries += failed.len();
        let again =
            futures::future::try_join_all(failed.iter().map(|index| translate(*index))).await?;
        for (index, (reply, retried)) in failed.iter().zip(again) {
            retries += usize::from(retried);
            replies[*index] = reply.unwrap_or_else(|| parts[*index].clone());
        }
        match self
            .masking
            .unmask(format, &stored.content, &replies, MAX_PART_CHARACTERS)
            .await?
        {
            Unmasked::Content(content) => Ok((Some(content), retries)),
            Unmasked::FailedParts(_) => Err(TranslationError::Provider),
        }
    }

    /// One part: no letters needs no call; otherwise up to two attempts,
    /// retrying a provider error or an unreadable reply. `None` when the part
    /// is already in the target language; also returns whether it was retried.
    async fn translate_part(
        &self,
        user: &MacroUserIdStr<'static>,
        part: &str,
        letters: bool,
        format: ContentFormat,
        language: Language,
    ) -> Result<(Option<String>, bool), TranslationError> {
        if !letters {
            return Ok((None, false));
        }
        for attempt in 0..2 {
            // The bound is shared by requests, not multiplied by each message's parts.
            let reply = {
                let _slot = self
                    .model_slots
                    .acquire()
                    .await
                    .map_err(|_| TranslationError::Provider)?;
                self.translator
                    .translate(user.clone(), part, format, language)
                    .await
                    // The provider's error text can quote the part; log its kind only.
                    .inspect_err(|_| tracing::warn!(attempt, "translation provider call failed"))
                    .ok()
                    .flatten()
            };
            match reply {
                Some(TranslatedPart::AlreadyInTarget) => return Ok((None, attempt > 0)),
                Some(TranslatedPart::Translated(text)) if text == part => {
                    return Ok((None, attempt > 0));
                }
                Some(TranslatedPart::Translated(text)) => return Ok((Some(text), attempt > 0)),
                None => {}
            }
        }
        Err(TranslationError::Provider)
    }
}

/// Letters outside tags (`<ZQxxxx/>` keys, HTML elements) and character
/// references; a part without any is not sent.
fn has_letters(part: &str) -> bool {
    let mut rest = part;
    while let Some(value) = rest.chars().next() {
        let after = &rest[value.len_utf8()..];
        let next = after.chars().next();
        let skip = match value {
            '<' if next.is_some_and(|next| next.is_ascii_alphabetic() || next == '/') => {
                after.find('>')
            }
            '&' if next.is_some_and(|next| next.is_ascii_alphanumeric() || next == '#') => after
                .find(|value: char| value == ';' || value.is_whitespace())
                .filter(|end| after.as_bytes()[*end] == b';'),
            value if value.is_alphabetic() => return true,
            _ => None,
        };
        rest = match skip {
            Some(end) => &after[end + 1..],
            None => after,
        };
    }
    false
}

fn outcome_name(response: &TranslateResponse) -> &'static str {
    if response.already_in_target {
        "already_in_target"
    } else {
        "translated"
    }
}

fn cache_key<T: Translator>(
    message: &TranslationMessage,
    stored: &StoredContent,
    language: Language,
) -> String {
    let id = message.id().to_string();
    let content = format!("{:x}", Sha256::digest(stored.content.as_bytes()));
    let mut digest = Sha256::new();
    for part in [
        PREPARATION_VERSION,
        T::IDENTITY.model,
        T::IDENTITY.version,
        message.kind(),
        &id,
        stored.format.as_str(),
        language.as_str(),
        &content,
    ] {
        digest.update((part.len() as u64).to_be_bytes());
        digest.update(part.as_bytes());
    }
    format!("message-translation:{:x}", digest.finalize())
}
