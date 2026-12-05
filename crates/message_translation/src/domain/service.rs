use std::{collections::HashMap, future::Future, str::FromStr, sync::Arc};

use ai_billing::AiAdmissionService;
use ai_usage::AiFeature;
use macro_user_id::user_id::MacroUserIdStr;
use model_user::Language;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use utoipa::ToSchema;
use uuid::Uuid;

use super::validation::{restored_piece, valid_result};

/// Provider model pinned for consistent cache and pricing.
pub const MODEL: &str = "google/gemini-4-hydrogen";
/// Change this when translation instructions or payload format change.
pub const PROMPT_VERSION: &str = "3";
const MAX_PIECES: usize = 64;
const MAX_TOTAL_CHARS: usize = 12_000;
const MAX_PIECE_CHARS: usize = 2_000;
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

/// A paragraph or sentence whose protected text is represented by numbered tokens.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TranslationPiece {
    /// Prose and ordered tokens such as `⟦0⟧`; never markup.
    pub text: String,
    /// Original protected values; empty strings mark formatting boundaries.
    pub placeholders: Vec<String>,
}

/// Message-scoped batch request. The server verifies every reconstructed piece.
#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TranslateRequest {
    /// Source message, authorized afresh even when every piece is cached.
    pub message: TranslationMessage,
    /// Paragraph/sentence pieces in display order.
    pub pieces: Vec<TranslationPiece>,
    /// App locale code, such as `fr` or `zh-Hant`.
    pub target_language: String,
}

/// Reads canonical stored text only after current message access succeeds.
#[async_trait::async_trait]
pub trait TranslationSource: Send + Sync {
    /// Return the source's stored display-text representations; reject missing or deleted messages.
    async fn load(
        &self,
        user: MacroUserIdStr<'static>,
        message: &TranslationMessage,
    ) -> Result<Vec<String>, TranslationError>;
}

/// A cache of individual translations. Keys are opaque SHA-256 digests.
pub trait TranslationCache: Send + Sync {
    /// Cache lookup, including an absent result.
    fn get(&self, key: &str) -> impl Future<Output = Result<Option<String>, Self::Err>> + Send;
    /// Persist a translation with an expiry chosen by the adapter.
    fn put(&self, key: &str, value: &str) -> impl Future<Output = Result<(), Self::Err>> + Send;
    /// Infrastructure error.
    type Err: std::error::Error + Send + Sync + 'static;
}

/// One metered model invocation, returning untrusted response text.
pub trait TranslationModel: Send + Sync {
    /// Translate a numbered batch with one system prompt.
    fn complete(
        &self,
        user: MacroUserIdStr<'static>,
        system: &str,
        input: &str,
    ) -> impl Future<Output = Result<String, Self::Err>> + Send;
    /// Provider error.
    type Err: std::error::Error + Send + Sync + 'static;
}

/// Failures exposed without source, prompt, or response content.
#[derive(Debug, thiserror::Error)]
pub enum TranslationError {
    /// Invalid bounds, placeholder structure, source membership, or locale.
    #[error("invalid translation request")]
    InvalidRequest,
    /// Missing, deleted, or inaccessible source message.
    #[error("translation source not found")]
    NotFound,
    /// The owning source service is unavailable.
    #[error("translation source unavailable")]
    Source,
    /// AI quota refusal.
    #[error(transparent)]
    Admission(#[from] ai_billing::AiAdmissionError),
    /// Provider failure.
    #[error("translation provider failed")]
    Provider,
    /// Provider returned invalid IDs or placeholders twice.
    #[error("translation provider returned an invalid result")]
    InvalidResult,
    /// Cache unavailable.
    #[error("translation cache unavailable")]
    Cache,
}

/// Authorized translation with per-piece caching and one model call per missed batch.
pub struct TranslationService<C, M> {
    cache: C,
    model: M,
    admission: Arc<dyn AiAdmissionService>,
    source: Arc<dyn TranslationSource>,
    model_slots: Semaphore,
}

#[derive(Serialize)]
struct ModelPiece<'a> {
    id: usize,
    text: &'a str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelResult {
    id: usize,
    text: String,
}

impl<C: TranslationCache, M: TranslationModel> TranslationService<C, M> {
    /// Bind the cache, model, admission service, and authorized source reader.
    pub fn new(
        cache: C,
        model: M,
        admission: Arc<dyn AiAdmissionService>,
        source: Arc<dyn TranslationSource>,
    ) -> Self {
        Self {
            cache,
            model,
            admission,
            source,
            model_slots: Semaphore::new(MAX_CONCURRENT_MODEL_CALLS),
        }
    }

    /// Validate current access and source membership before any cache or model operation.
    #[tracing::instrument(name = "translate.segments", skip_all, err, fields(
        message_type = request.message.kind(),
        message_id = %request.message.id(),
        segment_count = request.pieces.len() as i64,
        character_count = tracing::field::Empty,
        target_language = tracing::field::Empty,
        model = MODEL,
        cache_hits = tracing::field::Empty,
        cache_misses = tracing::field::Empty,
        retries = tracing::field::Empty
    ))]
    pub async fn translate(
        &self,
        user: MacroUserIdStr<'static>,
        request: TranslateRequest,
    ) -> Result<Vec<String>, TranslationError> {
        let language = Language::from_str(&request.target_language)
            .map_err(|_| TranslationError::InvalidRequest)?;
        let characters = request
            .pieces
            .iter()
            .map(|piece| piece.text.chars().count())
            .sum::<usize>();
        if request.pieces.len() > MAX_PIECES
            || characters > MAX_TOTAL_CHARS
            || request
                .pieces
                .iter()
                .any(|piece| piece.text.chars().count() > MAX_PIECE_CHARS)
        {
            return Err(TranslationError::InvalidRequest);
        }
        let source = self.source.load(user.clone(), &request.message).await?;
        let sources = source
            .iter()
            .map(|text| super::validation::normalized_text(text))
            .collect::<Vec<_>>();
        for piece in &request.pieces {
            let restored = restored_piece(piece).ok_or(TranslationError::InvalidRequest)?;
            let restored = super::validation::normalized_text(&restored);
            if restored.is_empty() || !sources.iter().any(|source| source.contains(&restored)) {
                return Err(TranslationError::InvalidRequest);
            }
        }
        let span = tracing::Span::current();
        span.record("target_language", language.as_str());
        span.record("character_count", characters as i64);
        let mut hits = 0_u64;
        let mut retries = 0_u8;
        let mut misses = Vec::new();
        let mut results = vec![String::new(); request.pieces.len()];
        let mut seen = HashMap::new();
        let mut originals = Vec::with_capacity(request.pieces.len());
        for (index, piece) in request.pieces.iter().enumerate() {
            let key = cache_key(&request.message, piece, language)?;
            if let Some(&original) = seen.get(&key) {
                originals.push(original);
                continue;
            }
            originals.push(index);
            seen.insert(key.clone(), index);
            if let Some(value) = self
                .cache
                .get(&key)
                .await
                .map_err(|_| TranslationError::Cache)?
                && valid_result(piece, &value)
            {
                results[index] = value;
                hits += 1;
            } else {
                misses.push((index, key));
            }
        }
        span.record("cache_hits", hits as i64);
        span.record("cache_misses", misses.len() as i64);
        span.record("retries", retries as i64);
        if !misses.is_empty() {
            // The bound is shared by requests, not multiplied by each caller's batch size.
            let _slot = self
                .model_slots
                .acquire()
                .await
                .map_err(|_| TranslationError::Provider)?;
            let system = format!(
                "{}\nTarget language: {}",
                include_str!("translation-prompt.txt"),
                language.as_str()
            );
            let input = misses
                .iter()
                .map(|(index, _)| ModelPiece {
                    id: *index,
                    text: &request.pieces[*index].text,
                })
                .collect::<Vec<_>>();
            let input =
                serde_json::to_string(&input).map_err(|_| TranslationError::InvalidRequest)?;
            let mut translated = None;
            for attempt in 0..=1 {
                self.admission
                    .admit(&user, AiFeature::MessageTranslation)
                    .await?;
                let raw = self
                    .model
                    .complete(user.clone(), &system, &input)
                    .await
                    .map_err(|_| TranslationError::Provider)?;
                if let Ok(batch) = serde_json::from_str::<Vec<ModelResult>>(&raw) {
                    let mut by_id = HashMap::new();
                    let valid = batch.len() == misses.len()
                        && batch.into_iter().all(|item| {
                            misses.iter().any(|(id, _)| *id == item.id)
                                && valid_result(&request.pieces[item.id], &item.text)
                                && by_id.insert(item.id, item.text).is_none()
                        });
                    if valid {
                        translated = Some(by_id);
                        break;
                    }
                }
                if attempt == 0 {
                    retries = 1;
                    span.record("retries", retries as i64);
                }
            }
            let mut translated = translated.ok_or(TranslationError::InvalidResult)?;
            // No result enters the cache until every item in the batch validates.
            for (index, key) in misses {
                let value = translated
                    .remove(&index)
                    .ok_or(TranslationError::InvalidResult)?;
                self.cache
                    .put(&key, &value)
                    .await
                    .map_err(|_| TranslationError::Cache)?;
                results[index] = value;
            }
        }
        for (index, original) in originals.into_iter().enumerate() {
            if index != original {
                results[index] = results[original].clone();
            }
        }
        Ok(results)
    }
}

fn cache_key(
    message: &TranslationMessage,
    piece: &TranslationPiece,
    language: Language,
) -> Result<String, TranslationError> {
    let piece = serde_json::to_string(piece).map_err(|_| TranslationError::InvalidRequest)?;
    let id = message.id().to_string();
    let mut digest = Sha256::new();
    for part in [
        PROMPT_VERSION,
        MODEL,
        message.kind(),
        &id,
        language.as_str(),
        &piece,
    ] {
        digest.update((part.len() as u64).to_be_bytes());
        digest.update(part.as_bytes());
    }
    Ok(format!("message-translation:{:x}", digest.finalize()))
}
