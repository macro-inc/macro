use std::{str::FromStr, sync::Arc, time::Instant};

use ai_billing_core::AiAdmissionService;
use ai_usage_core::AiFeature;
use macro_user_id::user_id::MacroUserIdStr;
use model_user::Language;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    html, markdown,
    translator::{TranslatedPart, Translator},
};

/// Change this whenever preparation, splitting or rebuild rules change.
pub const PREPARATION_VERSION: &str = "1";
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

/// An email body with its signature, quoted history and hidden content
/// replaced by `<x p="N"></x>`, originals in order.
#[derive(Debug, Deserialize)]
pub struct ProtectedHtml {
    /// The body with placeholders.
    pub html: String,
    /// Original markup per placeholder.
    pub regions: Vec<String>,
}

/// Finds the parts of an email that are never translated.
#[async_trait::async_trait]
pub trait ProtectedRegions: Send + Sync {
    /// Replace protected regions with placeholders.
    async fn protect(&self, html: &str) -> Result<ProtectedHtml, TranslationError>;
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
    /// The protected-region service is unavailable; nothing is translated without it.
    #[error("translation preparation unavailable")]
    Preparation,
    /// AI quota refusal.
    #[error(transparent)]
    Admission(#[from] ai_billing_core::AiAdmissionError),
    /// Provider failure, or a reply that stayed invalid after a retry.
    #[error("translation provider failed")]
    Provider,
}

/// A message ready for a translator.
enum Prepared {
    Markdown(markdown::Prepared),
    Html(html::Prepared),
}

/// One part's accepted outcome.
enum Outcome {
    Same,
    Markdown(String),
    Html(html::Checked),
}

impl Prepared {
    fn parts(&self) -> Vec<(&str, bool)> {
        match self {
            Self::Markdown(prepared) => prepared
                .parts
                .iter()
                .map(|part| (part.payload.as_str(), part.has_letters))
                .collect(),
            Self::Html(prepared) => prepared
                .parts
                .iter()
                .map(|part| (part.payload.as_str(), part.has_letters))
                .collect(),
        }
    }

    fn check(&self, part: usize, reply: &str) -> Option<Outcome> {
        match self {
            Self::Markdown(prepared) => prepared.check(part, reply).map(Outcome::Markdown),
            Self::Html(prepared) => prepared.check(part, reply).map(Outcome::Html),
        }
    }

    fn rebuild(&self, outcomes: Vec<Option<Outcome>>) -> Option<String> {
        match self {
            Self::Markdown(prepared) => prepared.rebuild(
                &outcomes
                    .into_iter()
                    .map(|outcome| match outcome {
                        Some(Outcome::Markdown(text)) => Some(text),
                        _ => None,
                    })
                    .collect::<Vec<_>>(),
            ),
            Self::Html(prepared) => prepared.rebuild(
                outcomes
                    .into_iter()
                    .map(|outcome| match outcome {
                        Some(Outcome::Html(checked)) => Some(checked),
                        _ => None,
                    })
                    .collect(),
            ),
        }
    }
}

/// Authorized whole-message translation: cache, preparation, parts, checks, rebuild.
pub struct TranslationService<C, T> {
    cache: C,
    translator: T,
    admission: Arc<dyn AiAdmissionService>,
    source: Arc<dyn TranslationSource>,
    regions: Arc<dyn ProtectedRegions>,
    model_slots: Semaphore,
}

impl<C: TranslationCache, T: Translator> TranslationService<C, T> {
    /// Bind the cache, translator, admission service, source reader and region finder.
    pub fn new(
        cache: C,
        translator: T,
        admission: Arc<dyn AiAdmissionService>,
        source: Arc<dyn TranslationSource>,
        regions: Arc<dyn ProtectedRegions>,
    ) -> Self {
        Self {
            cache,
            translator,
            admission,
            source,
            regions,
            model_slots: Semaphore::new(MAX_CONCURRENT_MODEL_CALLS),
        }
    }

    /// Authorize, then answer from the cache or translate the stored content.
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
    pub async fn translate(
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

        let prepared = match stored.format {
            ContentFormat::Markdown => Prepared::Markdown(markdown::prepare(
                &stored.content,
                MAX_PART_CHARACTERS,
                matches!(request.message, TranslationMessage::Email { .. }),
            )),
            ContentFormat::Html => {
                let protected = self.regions.protect(&stored.content).await?;
                Prepared::Html(
                    html::prepare(&protected.html, &protected.regions, MAX_PART_CHARACTERS)
                        .ok_or(TranslationError::TooLong)?,
                )
            }
        };
        let parts = prepared.parts();
        span.record("part_count", parts.len() as i64);
        span.record("characters_before", stored.content.chars().count() as i64);
        span.record(
            "characters_after",
            parts
                .iter()
                .filter(|(_, letters)| *letters)
                .map(|(payload, _)| payload.chars().count())
                .sum::<usize>() as i64,
        );
        span.record(
            "placeholder_count",
            parts
                .iter()
                .map(|(payload, _)| payload.matches("<x").count())
                .sum::<usize>() as i64,
        );
        // A block over the budget goes alone, up to a hard cap per call.
        if parts.len() > MAX_PARTS
            || parts
                .iter()
                .any(|(payload, _)| payload.chars().count() > MAX_PART_CHARACTERS * 2)
        {
            span.record("outcome", "too_long");
            return Err(TranslationError::TooLong);
        }

        let started = Instant::now();
        // The first part that fails twice cancels the rest.
        let results = futures::future::try_join_all(parts.iter().enumerate().map(
            |(index, (payload, letters))| {
                self.translate_part(
                    &user,
                    &prepared,
                    index,
                    payload,
                    *letters,
                    stored.format,
                    language,
                )
            },
        ))
        .await;
        span.record("provider_latency_ms", started.elapsed().as_millis() as i64);
        let results = results.inspect_err(|_| {
            span.record("outcome", "failed");
        })?;
        let mut outcomes = Vec::with_capacity(results.len());
        let mut retries = 0_u64;
        for (outcome, retried) in results {
            retries += u64::from(retried);
            outcomes.push(outcome);
        }
        span.record("retries", retries as i64);

        let already_in_target = outcomes
            .iter()
            .all(|outcome| matches!(outcome, Outcome::Same));
        let content = if already_in_target {
            None
        } else {
            Some(
                prepared
                    .rebuild(outcomes.into_iter().map(Some).collect())
                    .ok_or_else(|| {
                        span.record("outcome", "failed");
                        TranslationError::Provider
                    })?,
            )
        };
        let response = TranslateResponse {
            already_in_target,
            format: stored.format,
            content,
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

    /// One part: no letters needs no call; otherwise up to two attempts, each
    /// admitted and checked, retrying a provider error or an unusable reply.
    /// Returns the outcome and whether it was retried.
    #[expect(
        clippy::too_many_arguments,
        reason = "per-part state for one call site"
    )]
    async fn translate_part(
        &self,
        user: &MacroUserIdStr<'static>,
        prepared: &Prepared,
        index: usize,
        payload: &str,
        letters: bool,
        format: ContentFormat,
        language: Language,
    ) -> Result<(Outcome, bool), TranslationError> {
        if !letters {
            return Ok((Outcome::Same, false));
        }
        for attempt in 0..2 {
            self.admission
                .admit(user, AiFeature::MessageTranslation)
                .await?;
            // The bound is shared by requests, not multiplied by each message's parts.
            let reply = {
                let _slot = self
                    .model_slots
                    .acquire()
                    .await
                    .map_err(|_| TranslationError::Provider)?;
                self.translator
                    .translate(user.clone(), payload, format, language)
                    .await
                    // The provider's error text can quote the part; log its kind only.
                    .inspect_err(|_| tracing::warn!(attempt, "translation provider call failed"))
                    .ok()
                    .flatten()
            };
            let outcome = match reply {
                Some(TranslatedPart::AlreadyInTarget) => Some(Outcome::Same),
                Some(TranslatedPart::Translated(text)) if text == payload => Some(Outcome::Same),
                Some(TranslatedPart::Translated(text)) => prepared.check(index, &text),
                None => None,
            };
            if let Some(outcome) = outcome {
                return Ok((outcome, attempt > 0));
            }
        }
        Err(TranslationError::Provider)
    }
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
