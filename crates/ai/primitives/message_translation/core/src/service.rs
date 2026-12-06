use std::{collections::HashMap, future::Future, str::FromStr, sync::Arc};

use ai_billing_core::AiAdmissionService;
use ai_usage_core::AiFeature;
use macro_user_id::user_id::MacroUserIdStr;
use model_user::Language;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use utoipa::ToSchema;
use uuid::Uuid;

use super::validation::{normalized_text, source_contains, valid_translation};

/// Provider model pinned for consistent cache and pricing.
pub const MODEL: &str = "google/gemini-4-hydrogen";
/// Change this when translation instructions or payload format change.
pub const PROMPT_VERSION: &str = "7";
// The shared budget in apps/web/src/features/message-translation/AGENTS.md. A
// single block may exceed it: the client sends an oversized block alone.
const MAX_BATCH_CHARACTERS: usize = 12_000;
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

/// Message-scoped batch request. Each block is one leaf text block as keyed inline HTML.
#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TranslateRequest {
    /// Source message, authorized afresh even when every block is cached.
    pub message: TranslationMessage,
    /// Keyed inline HTML blocks in display order.
    pub blocks: Vec<String>,
    /// App locale code, such as `fr` or `zh-Hant`.
    pub target_language: String,
}

/// Ordered results for one request.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TranslateResponse {
    /// True when the model found the content already in the target language;
    /// every block is then null and the client keeps the original.
    pub already_in_target: bool,
    /// Validated HTML or null per block, in input order.
    pub blocks: Vec<Option<String>>,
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
    /// Invalid bounds, block structure, source membership, or locale.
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
    Admission(#[from] ai_billing_core::AiAdmissionError),
    /// Provider failure.
    #[error("translation provider failed")]
    Provider,
    /// Cache unavailable.
    #[error("translation cache unavailable")]
    Cache,
}

/// Authorized translation with per-block caching and one model call per missed batch.
pub struct TranslationService<C, M> {
    cache: C,
    model: M,
    admission: Arc<dyn AiAdmissionService>,
    source: Arc<dyn TranslationSource>,
    model_slots: Semaphore,
}

#[derive(Serialize)]
struct ModelBlock<'a> {
    id: usize,
    text: &'a str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelResult {
    id: usize,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AlreadyInTarget {
    already_in_target: bool,
}

/// The model either translates every block or reports the batch already in the target language.
#[derive(Deserialize)]
#[serde(untagged)]
enum ModelReply {
    Same(AlreadyInTarget),
    Translated(Vec<ModelResult>),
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
        block_count = request.blocks.len() as i64,
        failed_blocks = tracing::field::Empty,
        character_count = tracing::field::Empty,
        target_language = tracing::field::Empty,
        model = MODEL,
        cache_hits = tracing::field::Empty,
        cache_misses = tracing::field::Empty,
        retries = tracing::field::Empty,
        already_in_target = tracing::field::Empty
    ))]
    pub async fn translate(
        &self,
        user: MacroUserIdStr<'static>,
        request: TranslateRequest,
    ) -> Result<TranslateResponse, TranslationError> {
        let language = Language::from_str(&request.target_language)
            .map_err(|_| TranslationError::InvalidRequest)?;
        let characters = request
            .blocks
            .iter()
            .map(|block| block.chars().count())
            .sum::<usize>();
        let batch =
            serde_json::to_string(&request.blocks).map_err(|_| TranslationError::InvalidRequest)?;
        if request.blocks.len() > 1 && batch.encode_utf16().count() > MAX_BATCH_CHARACTERS {
            return Err(TranslationError::InvalidRequest);
        }
        let source = self.source.load(user.clone(), &request.message).await?;
        let sources = source
            .iter()
            .map(|text| normalized_text(text))
            .collect::<Vec<_>>();
        if !request
            .blocks
            .iter()
            .all(|block| source_contains(block, &sources))
        {
            return Err(TranslationError::InvalidRequest);
        }
        let span = tracing::Span::current();
        span.record("target_language", language.as_str());
        span.record("character_count", characters as i64);
        let mut hits = 0_u64;
        let mut retries = 0_u8;
        let mut misses = Vec::new();
        let mut results = vec![None; request.blocks.len()];
        let mut failures = 0_usize;
        let mut seen = HashMap::new();
        let mut originals = Vec::with_capacity(request.blocks.len());
        for (index, block) in request.blocks.iter().enumerate() {
            let key = cache_key(&request.message, block, language)?;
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
            {
                results[index] = Some(value);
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
                .map(|(index, _)| ModelBlock {
                    id: *index,
                    text: &request.blocks[*index],
                })
                .collect::<Vec<_>>();
            let input =
                serde_json::to_string(&input).map_err(|_| TranslationError::InvalidRequest)?;
            let mut translated = None;
            let mut same = false;
            for attempt in 0..=1 {
                self.admission
                    .admit(&user, AiFeature::MessageTranslation)
                    .await?;
                let raw = self
                    .model
                    .complete(user.clone(), &system, &input)
                    .await
                    .map_err(|_| TranslationError::Provider)?;
                let reply = serde_json::from_str::<ModelReply>(&raw);
                if let Ok(ModelReply::Same(AlreadyInTarget {
                    already_in_target: true,
                })) = reply
                {
                    same = true;
                    break;
                }
                if let Ok(ModelReply::Translated(batch)) = reply {
                    let mut by_id = HashMap::new();
                    let valid = batch.len() == misses.len()
                        && batch.into_iter().all(|item| {
                            misses.iter().any(|(id, _)| *id == item.id)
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
            // A malformed envelope leaves every block original. An invalid individual
            // block does not discard its valid siblings or enter the cache.
            // Content already in the target language is cached as itself, so a
            // repeat request reports the same without a model call.
            for (index, key) in misses {
                let valid = if same {
                    Some(request.blocks[index].clone())
                } else {
                    translated
                        .as_mut()
                        .and_then(|batch| batch.remove(&index))
                        .filter(|value| valid_translation(&request.blocks[index], value))
                };
                if let Some(value) = valid {
                    self.cache
                        .put(&key, &value)
                        .await
                        .map_err(|_| TranslationError::Cache)?;
                    results[index] = Some(value);
                } else {
                    failures += 1;
                }
            }
        }
        for (index, original) in originals.into_iter().enumerate() {
            if index != original {
                results[index] = results[original].clone();
            }
        }
        span.record("failed_blocks", failures as i64);
        let already_in_target = results
            .iter()
            .zip(&request.blocks)
            .all(|(result, block)| result.as_deref() == Some(block.as_str()));
        span.record("already_in_target", already_in_target);
        if already_in_target {
            results.fill(None);
        }
        Ok(TranslateResponse {
            already_in_target,
            blocks: results,
        })
    }
}

fn cache_key(
    message: &TranslationMessage,
    block: &str,
    language: Language,
) -> Result<String, TranslationError> {
    let block = serde_json::to_string(block).map_err(|_| TranslationError::InvalidRequest)?;
    let id = message.id().to_string();
    let mut digest = Sha256::new();
    for part in [
        PROMPT_VERSION,
        MODEL,
        message.kind(),
        &id,
        language.as_str(),
        &block,
    ] {
        digest.update((part.len() as u64).to_be_bytes());
        digest.update(part.as_bytes());
    }
    Ok(format!("message-translation:{:x}", digest.finalize()))
}
