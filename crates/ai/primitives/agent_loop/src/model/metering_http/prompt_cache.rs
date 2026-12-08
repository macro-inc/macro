//! Why a model call missed the provider's prompt cache.
//!
//! Every metered call is compared with the previous call of its session in
//! this process: the agent session and feature when the call has one, its run
//! otherwise. The comparison works on the request as sent, reduced to hashes
//! (model, tier, effort, tools, system prompt, and each conversation item
//! without cache markers), so it covers every provider and keeps no content.
//! A miss gets the first part that changed, in the order a provider's cache
//! prefix reads, or `unexplained` when none did: the provider routed the call
//! elsewhere, evicted the entry, or let it expire.
//!
//! OpenAI Responses and Anthropic Messages also diagnose a miss themselves
//! when a request names the previous response of the same model. These
//! fields only ask for a diagnosis and never change caching; they are sent
//! to the providers' own hosts only, where both were verified to accept them
//! on every model Macro routes there.

#[cfg(test)]
mod test;

use std::future::Future;
use std::hash::{DefaultHasher, Hasher as _};
use std::num::NonZeroUsize;
use std::sync::{Arc, LazyLock, Mutex};

use ai_usage_core::financial::{ProviderOutcome, RunId, UsageEvidence};
use ai_usage_core::{
    AiFeature, CallDiagnostics, DerivedCacheMiss, PromptCacheDiagnosis, PromptCacheOutcome,
    ProviderCacheMiss, ServiceTier,
};
use genai_telemetry::{GenAiSpanExt as _, attr};
use lru::LruCache;
use macro_uuid::Uuid;
use serde_json::{Value, json};

use super::Facts;
use crate::model::metering::{MeteringContext, WireProtocol};
use crate::system_prompt::MeasuredSection;

/// The only Anthropic host asked for cache diagnostics.
const ANTHROPIC_HOST: &str = "api.anthropic.com";
/// The only OpenAI host asked for cache diagnostics.
const OPENAI_HOST: &str = "api.openai.com";
const ANTHROPIC_PROVIDER: &str = "anthropic";
const OPENAI_PROVIDER: &str = "openai";

/// Sessions whose previous call is remembered; the least recent is dropped.
const REMEMBERED_SESSIONS: NonZeroUsize = match NonZeroUsize::new(4096) {
    Some(sessions) => sessions,
    None => NonZeroUsize::MIN,
};

/// Tokens a call may read short of the previous call's whole prompt and still
/// count as a hit: providers cache in blocks (OpenAI rounds down to 128
/// tokens on older models) and the last block of a prompt can stay unwritten.
const PARTIAL_MISS_TOLERANCE: u64 = 1024;

/// The longest provider word (a reason or tier) recorded as it came.
const MAX_PROVIDER_WORD_CHARS: usize = 64;

static PREVIOUS_CALLS: LazyLock<Mutex<LruCache<Lineage, PreviousCall>>> =
    LazyLock::new(|| Mutex::new(LruCache::new(REMEMBERED_SESSIONS)));

tokio::task_local! {
    static PROMPT_SECTIONS: Arc<[MeasuredSection]>;
}

/// Run a model call with its session's system prompt sections in reach of
/// the transport, so a miss can name the section that changed.
pub(crate) async fn with_prompt_sections<F: Future>(
    sections: Option<Arc<[MeasuredSection]>>,
    call: F,
) -> F::Output {
    match sections {
        Some(sections) => PROMPT_SECTIONS.scope(sections, call).await,
        None => call.await,
    }
}

/// The calls one cache comparison runs over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Lineage {
    /// An agent session's calls for one feature: its turns span runs.
    Session {
        agent_session_id: Uuid,
        feature: AiFeature,
    },
    /// The attempts of one run outside an agent session.
    Run(RunId),
}

impl Lineage {
    fn of(context: &MeteringContext) -> Self {
        let usage = context.usage();
        match usage.agent_session_id {
            Some(agent_session_id) => Self::Session {
                agent_session_id,
                feature: usage.feature,
            },
            None => Self::Run(context.run_id()),
        }
    }
}

/// A request reduced to what the provider's cache prefix depends on, as
/// hashes. Never content.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RequestShape {
    model: String,
    /// The requested service tier and speed.
    tier: u64,
    /// Every reasoning, thinking and effort setting.
    effort: u64,
    /// Tool definitions and tool choice.
    tools: u64,
    system: u64,
    /// One hash per conversation item, in order.
    history: Vec<u64>,
    /// The session's system prompt sections, when the call came through a
    /// session that measured them.
    sections: Option<Arc<[MeasuredSection]>>,
}

impl RequestShape {
    fn of(protocol: WireProtocol, model: &str, body: &Value) -> Self {
        let mut system = Vec::new();
        let mut history = Vec::new();
        match protocol {
            WireProtocol::Anthropic => {
                system.extend(body.get("system"));
                history.extend(items(body.get("messages")));
            }
            WireProtocol::Gemini => {
                system.extend(body.get("systemInstruction"));
                history.extend(items(body.get("contents")));
            }
            WireProtocol::Responses | WireProtocol::ChatCompletions => {
                system.extend(body.get("instructions"));
                let conversation = if protocol == WireProtocol::Responses {
                    body.get("input")
                } else {
                    body.get("messages")
                };
                // System and developer items that lead the conversation are
                // the system prompt; any later one is part of the history.
                let mut leading = true;
                for item in items(conversation) {
                    let role = item.get("role").and_then(Value::as_str);
                    leading = leading && matches!(role, Some("system" | "developer"));
                    if leading {
                        system.push(item);
                    } else {
                        history.push(item);
                    }
                }
            }
        }
        Self {
            model: model.to_owned(),
            tier: hash_values([body.get("service_tier"), body.get("speed")]),
            effort: hash_values([
                body.get("reasoning"),
                body.get("reasoning_effort"),
                body.get("thinking"),
                body.get("output_config"),
                body.pointer("/generationConfig/thinkingConfig"),
            ]),
            tools: hash_values([
                body.get("tools"),
                body.get("tool_choice"),
                body.get("toolConfig"),
            ]),
            system: hash_values(system.into_iter().map(Some)),
            history: history.into_iter().map(hash_value).collect(),
            sections: PROMPT_SECTIONS.try_with(Arc::clone).ok(),
        }
    }

    /// What changed since `previous`, in the order a cache prefix reads.
    fn changed_since(&self, previous: &Self) -> DerivedCacheMiss {
        if self.model != previous.model {
            DerivedCacheMiss::ModelChanged
        } else if self.tier != previous.tier {
            DerivedCacheMiss::ServiceTierChanged
        } else if self.effort != previous.effort {
            DerivedCacheMiss::ReasoningEffortChanged
        } else if self.tools != previous.tools {
            DerivedCacheMiss::ToolsChanged
        } else if self.system != previous.system {
            DerivedCacheMiss::SystemChanged
        } else if !self.history.starts_with(&previous.history) {
            DerivedCacheMiss::HistoryChanged
        } else {
            DerivedCacheMiss::Unexplained
        }
    }

    /// The first system prompt section whose hash differs from `previous`'s.
    fn changed_section(&self, previous: &Self) -> Option<&'static str> {
        let (Some(current), Some(previous)) = (&self.sections, &previous.sections) else {
            return None;
        };
        let changed = current
            .iter()
            .zip(previous.iter())
            .find(|(current, previous)| current != previous)
            .map(|(current, _)| current)
            .or_else(|| current.get(previous.len()));
        match changed {
            Some(section) => Some(section.section.into()),
            // The session dropped its last section(s).
            None if current.len() < previous.len() => previous
                .get(current.len())
                .map(|section| section.section.into()),
            None => None,
        }
    }
}

/// The last call of a lineage, kept to compare the next one with.
#[derive(Debug, Clone)]
struct PreviousCall {
    shape: RequestShape,
    /// The provider's id for its response, which a diagnosis names.
    response_id: Option<String>,
    /// Every prompt token it sent, cached or not.
    prompt_tokens: u64,
}

/// One metered call's cache comparison, from request to response.
pub(super) struct CacheProbe {
    lineage: Lineage,
    shape: RequestShape,
    previous: Option<PreviousCall>,
}

impl CacheProbe {
    /// Reduce the request to its shape, find the previous call of its
    /// lineage, and record the conversation hashes on the current (model
    /// call) span.
    pub(super) fn start(
        protocol: WireProtocol,
        model: &str,
        context: &MeteringContext,
        body: &Value,
    ) -> Self {
        let lineage = Lineage::of(context);
        let shape = RequestShape::of(protocol, model, body);
        let previous = PREVIOUS_CALLS
            .lock()
            .ok()
            .and_then(|mut calls| calls.get(&lineage).cloned());
        let span = tracing::Span::current();
        span.set_str(
            attr::MACRO_PROMPT_HISTORY_HASH,
            hex(hash_all(&shape.history)),
        );
        if let Some(previous) = &previous
            && let Some(prefix) = shape.history.get(..previous.shape.history.len())
        {
            span.set_str(
                attr::MACRO_PROMPT_HISTORY_PREFIX_HASH,
                hex(hash_all(prefix)),
            );
        }
        Self {
            lineage,
            shape,
            previous,
        }
    }

    /// Ask the provider to diagnose a miss against the previous response of
    /// the same lineage and model, where the provider's own host serves the
    /// call. Returns whether `body` changed.
    pub(super) fn request_diagnostics(
        &self,
        provider: &str,
        protocol: WireProtocol,
        host: Option<&str>,
        body: &mut Value,
    ) -> bool {
        let previous_response = self
            .previous
            .as_ref()
            .filter(|previous| previous.shape.model == self.shape.model)
            .and_then(|previous| previous.response_id.clone());
        let Some(object) = body.as_object_mut() else {
            return false;
        };
        match (protocol, provider, host) {
            // Anthropic keeps a fingerprint only of requests that carry the
            // object, so the first call of a lineage opts in with a null id.
            (WireProtocol::Anthropic, ANTHROPIC_PROVIDER, Some(ANTHROPIC_HOST)) => {
                if object.contains_key("diagnostics") {
                    return false;
                }
                object.insert(
                    "diagnostics".to_owned(),
                    json!({ "previous_message_id": previous_response }),
                );
                true
            }
            (WireProtocol::Responses, OPENAI_PROVIDER, Some(OPENAI_HOST)) => {
                let Some(previous_response) = previous_response else {
                    return false;
                };
                let options = object
                    .entry("prompt_cache_options")
                    .or_insert_with(|| json!({}));
                let Some(options) = options.as_object_mut() else {
                    return false;
                };
                if options.contains_key("comparison_response_id") {
                    return false;
                }
                options.insert(
                    "comparison_response_id".to_owned(),
                    Value::from(previous_response),
                );
                true
            }
            _ => false,
        }
    }

    /// Diagnose the call from its response, record it on `span`, and keep
    /// the call as its lineage's previous one.
    pub(super) fn finish(self, facts: &Facts, span: &tracing::Span) -> CallDiagnostics {
        let service_tier = facts
            .delivered_speed()
            .map(|tier| provider_word(tier).parse::<ServiceTier>())
            .and_then(Result::ok);
        if let Some(tier) = &service_tier {
            span.set_str(attr::MACRO_RESPONSE_SERVICE_TIER, tier.to_string());
        }
        let UsageEvidence::Reported(tokens) = facts.evidence() else {
            return CallDiagnostics {
                service_tier,
                prompt_cache: None,
            };
        };
        let read = tokens.cache_read();
        let prompt_tokens = tokens
            .input()
            .saturating_add(read)
            .saturating_add(tokens.cache_write());
        let outcome = match &self.previous {
            _ if read == 0 => PromptCacheOutcome::Miss,
            Some(previous)
                if read.saturating_add(PARTIAL_MISS_TOLERANCE) < previous.prompt_tokens =>
            {
                PromptCacheOutcome::PartialMiss
            }
            _ => PromptCacheOutcome::Hit,
        };
        let (derived_reason, changed_section) = match (&self.previous, outcome) {
            (_, PromptCacheOutcome::Hit) => (None, None),
            (None, _) => (Some(DerivedCacheMiss::FirstCall), None),
            (Some(previous), _) => (
                Some(self.shape.changed_since(&previous.shape)),
                self.shape.changed_section(&previous.shape),
            ),
        };
        let diagnosis = PromptCacheDiagnosis {
            outcome,
            provider_reason: facts.provider_cache_miss.clone(),
            derived_reason,
            changed_section,
        };
        span.set_str(attr::MACRO_PROMPT_CACHE_OUTCOME, outcome.to_string());
        if let Some(reason) = &diagnosis.provider_reason {
            span.set_str(attr::MACRO_PROMPT_CACHE_PROVIDER_REASON, reason.to_string());
        }
        if let Some(reason) = derived_reason {
            span.set_str(attr::MACRO_PROMPT_CACHE_DERIVED_REASON, reason.to_string());
        }
        if let Some(section) = changed_section {
            span.set_str(attr::MACRO_PROMPT_CACHE_CHANGED_SECTION, section);
        }
        // A failed call cached nothing a later call can count on.
        if facts.outcome == ProviderOutcome::Succeeded
            && let Ok(mut calls) = PREVIOUS_CALLS.lock()
        {
            calls.put(
                self.lineage,
                PreviousCall {
                    shape: self.shape,
                    response_id: facts.response_id.clone(),
                    prompt_tokens,
                },
            );
        }
        CallDiagnostics {
            service_tier,
            prompt_cache: Some(diagnosis),
        }
    }
}

/// The provider's own cache diagnosis in a response (OpenAI Responses'
/// response object, Anthropic's message), or `None` when it reports none or
/// a hit.
pub(super) fn provider_cache_miss(
    protocol: WireProtocol,
    response: &Value,
) -> Option<ProviderCacheMiss> {
    let word = match protocol {
        // `diagnostics: null` means nothing diverged; a null reason means
        // the comparison had not finished.
        WireProtocol::Anthropic => match response
            .get("diagnostics")?
            .as_object()?
            .get("cache_miss_reason")
        {
            Some(Value::Object(reason)) => reason.get("type")?.as_str()?,
            Some(Value::Null) => "pending",
            _ => return None,
        },
        WireProtocol::Responses => {
            let diagnostics = response.get("prompt_cache_diagnostics")?;
            match diagnostics.get("type")?.as_str()? {
                "cache_hit" => return None,
                "cache_miss" => diagnostics
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("cache_miss"),
                other => other,
            }
        }
        WireProtocol::ChatCompletions | WireProtocol::Gemini => return None,
    };
    provider_word(word).parse().ok()
}

/// A word a provider chose, kept only when it reads as an identifier.
fn provider_word(word: &str) -> &str {
    let identifier = !word.is_empty()
        && word.len() <= MAX_PROVIDER_WORD_CHARS
        && word
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
    if identifier { word } else { "unrecognized" }
}

fn items(list: Option<&Value>) -> impl Iterator<Item = &Value> {
    list.and_then(Value::as_array).into_iter().flatten()
}

fn hash_value(value: &Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    feed(&mut hasher, value);
    hasher.finish()
}

fn hash_values<'a>(values: impl IntoIterator<Item = Option<&'a Value>>) -> u64 {
    let mut hasher = DefaultHasher::new();
    for value in values {
        match value {
            Some(value) => feed(&mut hasher, value),
            None => hasher.write_u8(0xff),
        }
    }
    hasher.finish()
}

fn hash_all(hashes: &[u64]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for hash in hashes {
        hasher.write_u64(*hash);
    }
    hasher.finish()
}

/// Hash a JSON value's structure and text, leaving out `cache_control`
/// markers, which move to the newest message on every call.
fn feed(hasher: &mut DefaultHasher, value: &Value) {
    match value {
        Value::Null => hasher.write_u8(0),
        Value::Bool(value) => {
            hasher.write_u8(1);
            hasher.write_u8(u8::from(*value));
        }
        Value::Number(number) => {
            hasher.write_u8(2);
            hasher.write(number.to_string().as_bytes());
        }
        Value::String(text) => {
            hasher.write_u8(3);
            hasher.write_usize(text.len());
            hasher.write(text.as_bytes());
        }
        Value::Array(values) => {
            hasher.write_u8(4);
            hasher.write_usize(values.len());
            for value in values {
                feed(hasher, value);
            }
        }
        Value::Object(object) => {
            hasher.write_u8(5);
            for (key, value) in object {
                if key == "cache_control" {
                    continue;
                }
                hasher.write_usize(key.len());
                hasher.write(key.as_bytes());
                feed(hasher, value);
            }
            hasher.write_u8(6);
        }
    }
}

fn hex(hash: u64) -> String {
    format!("{hash:016x}")
}
