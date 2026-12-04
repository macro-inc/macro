use std::{collections::HashMap, future::Future, str::FromStr, sync::Arc};

use ai_billing::AiAdmissionService;
use ai_usage::AiFeature;
use futures::{StreamExt, stream};
use macro_user_id::user_id::MacroUserIdStr;
use model_user::Language;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use utoipa::ToSchema;

/// Provider model pinned for consistent cache and pricing.
pub const MODEL: &str = "google/gemini-4-hydrogen";
/// Change this when translation instructions or payload format change.
pub const PROMPT_VERSION: &str = "2";
const MAX_SEGMENTS: usize = 64;
const MAX_TOTAL_CHARS: usize = 12_000;
const MAX_SEGMENT_CHARS: usize = 2_000;
const MAX_CONCURRENT_MODEL_CALLS: usize = 4;

/// HTTP request for a set of segments in source order.
#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TranslateRequest {
    /// Plain text segments to translate.
    pub segments: Vec<String>,
    /// App locale code, such as `fr` or `zh-Hant`.
    pub target_language: String,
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
    /// Translate one uncached segment in a single-element JSON array.
    fn complete(
        &self,
        user: MacroUserIdStr<'static>,
        system: &str,
        input: &str,
    ) -> impl Future<Output = Result<String, Self::Err>> + Send;
    /// Provider error.
    type Err: std::error::Error + Send + Sync + 'static;
}

/// Failures exposed without prompt or response content.
#[derive(Debug, thiserror::Error)]
pub enum TranslationError {
    /// Invalid input bounds or locale.
    #[error("invalid translation request")]
    InvalidRequest,
    /// AI quota refusal.
    #[error(transparent)]
    Admission(#[from] ai_billing::AiAdmissionError),
    /// Provider failure.
    #[error("translation provider failed")]
    Provider,
    /// Provider returned invalid JSON or an incorrect array length twice.
    #[error("translation provider returned an invalid result")]
    InvalidResult,
    /// Cache unavailable.
    #[error("translation cache unavailable")]
    Cache,
}

/// Translation use case. Validation and deduplication happen before model admission.
pub struct TranslationService<C, M> {
    cache: C,
    model: M,
    admission: Arc<dyn AiAdmissionService>,
}

struct SegmentTranslation {
    result: Result<String, TranslationError>,
    retries: u8,
}
impl<C: TranslationCache, M: TranslationModel> TranslationService<C, M> {
    /// Bind the cache, model and shared AI admission service.
    pub fn new(cache: C, model: M, admission: Arc<dyn AiAdmissionService>) -> Self {
        Self {
            cache,
            model,
            admission,
        }
    }

    /// Translate in input order; cache misses are sent once per unique segment.
    #[tracing::instrument(name = "translate.segments", skip_all, err, fields(
        segment_count = request.segments.len() as i64,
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
        let character_count = request
            .segments
            .iter()
            .map(|s| s.chars().count())
            .sum::<usize>();
        let span = tracing::Span::current();
        span.record("target_language", language.as_str());
        span.record("character_count", character_count as i64);
        if request.segments.len() > MAX_SEGMENTS || character_count > MAX_TOTAL_CHARS {
            return Err(TranslationError::InvalidRequest);
        }
        if request
            .segments
            .iter()
            .any(|s| s.chars().count() > MAX_SEGMENT_CHARS)
        {
            return Err(TranslationError::InvalidRequest);
        }

        let mut hits = 0_i64;
        let mut misses_count = 0_i64;
        let mut retries = 0_i64;
        // Record counters after the operation settles, including failed retries and
        // cache writes. Errors must never expose the model's untrusted response.
        let outcome = async {
            let mut result = vec![String::new(); request.segments.len()];
            let mut seen = HashMap::<String, usize>::new();
            let mut misses = Vec::<(String, String)>::new();
            for (index, segment) in request.segments.iter().enumerate() {
                let key = cache_key(segment, language);
                if seen.contains_key(&key) {
                    continue;
                }
                seen.insert(key.clone(), index);
                if let Some(value) = self
                    .cache
                    .get(&key)
                    .await
                    .map_err(|_| TranslationError::Cache)?
                {
                    result[index] = value;
                    hits += 1;
                } else {
                    misses.push((key, segment.clone()));
                    misses_count += 1;
                }
            }
            if !misses.is_empty() {
                let system = format!(
                    "{}\nTarget language: {}",
                    include_str!("translation-prompt.txt"),
                    language.as_str()
                );
                // Each cache key owns an independent model context. A hostile
                // segment must never influence the cached result of another.
                // Drain every started call, even on failure, to retain metering.
                let translations = stream::iter(misses)
                    .map(|(key, segment)| {
                        let user = user.clone();
                        let system = &system;
                        async move { (key, self.translate_segment(user, system, &segment).await) }
                    })
                    .buffer_unordered(MAX_CONCURRENT_MODEL_CALLS)
                    .collect::<Vec<_>>()
                    .await;
                let mut first_error = None;
                for (key, translation) in translations {
                    retries += i64::from(translation.retries);
                    match translation.result {
                        Ok(value) => {
                            if self.cache.put(&key, &value).await.is_err() {
                                first_error.get_or_insert(TranslationError::Cache);
                            }
                            if let Some(&index) = seen.get(&key) {
                                result[index] = value;
                            }
                        }
                        Err(error) => {
                            first_error.get_or_insert(error);
                        }
                    }
                }
                if let Some(error) = first_error {
                    return Err(error);
                }
            }
            for (index, segment) in request.segments.iter().enumerate() {
                let key = cache_key(segment, language);
                if let Some(&original) = seen.get(&key)
                    && original != index
                {
                    result[index] = result[original].clone();
                }
            }
            Ok(result)
        }
        .await;
        span.record("cache_hits", hits);
        span.record("cache_misses", misses_count);
        span.record("retries", retries);
        outcome
    }

    async fn translate_segment(
        &self,
        user: MacroUserIdStr<'static>,
        system: &str,
        segment: &str,
    ) -> SegmentTranslation {
        let mut retries = 0;
        let result = async {
            let payload =
                serde_json::to_string(&[segment]).map_err(|_| TranslationError::InvalidRequest)?;
            for attempt in 0..=1 {
                self.admission
                    .admit(&user, AiFeature::MessageTranslation)
                    .await?;
                let raw = self
                    .model
                    .complete(user.clone(), system, &payload)
                    .await
                    .map_err(|_| TranslationError::Provider)?;
                if let Ok(mut values) = serde_json::from_str::<Vec<String>>(&raw)
                    && values.len() == 1
                    && let Some(value) = values.pop()
                {
                    return Ok(value);
                }
                if attempt == 0 {
                    retries = 1;
                }
            }
            Err(TranslationError::InvalidResult)
        }
        .await;
        SegmentTranslation { result, retries }
    }
}

fn cache_key(segment: &str, language: Language) -> String {
    let mut digest = Sha256::new();
    for part in [PROMPT_VERSION, MODEL, language.as_str(), segment] {
        digest.update((part.len() as u64).to_be_bytes());
        digest.update(part.as_bytes());
    }
    format!("message-translation:{:x}", digest.finalize())
}
