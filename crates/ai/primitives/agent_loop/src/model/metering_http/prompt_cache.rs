//! Why a model call missed the provider's prompt cache.
//!
//! Every metered call is compared with the previous call of its session in
//! this process: the agent session and feature when the call has one, its run
//! otherwise. The comparison works on the request as sent, reduced to hashes
//! (model, tier, effort, tools, system prompt, and each conversation item
//! without Anthropic cache breakpoint markers), so it covers every provider
//! and keeps no content. A miss gets the first part that changed, in the order
//! a provider's cache prefix reads, or `unexplained` when no request-side
//! change was detected (for example provider routing, eviction, or TTL).
//!
//! OpenAI Responses and Anthropic Messages also diagnose a miss themselves
//! when a request names the previous response of the same lineage, model,
//! official HTTPS endpoint, and credential scope. These fields only ask for a
//! diagnosis and never change caching; unrecognized provider reasons and tiers
//! collapse to `"unknown"` before reaching spans or storage.

#[cfg(test)]
mod test;

use std::collections::hash_map::RandomState;
use std::future::Future;
use std::hash::{BuildHasher as _, DefaultHasher, Hasher as _};
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use ai_usage_core::financial::{ProviderOutcome, RunId, UsageEvidence};
use ai_usage_core::{
    AiFeature, CallDiagnostics, DerivedCacheMiss, PromptCacheDiagnosis, PromptCacheOutcome,
    ProviderCacheMiss, ServiceTier,
};
use genai_telemetry::{GenAiSpanExt as _, attr};
use lru::LruCache;
use macro_uuid::Uuid;
use rig_core::http_client::{HeaderMap, Request};
use serde_json::{Value, json};

use super::Facts;
use crate::model::metering::{MeteringContext, WireProtocol};
use crate::system_prompt::MeasuredSection;

/// The only Anthropic host asked for cache diagnostics.
const ANTHROPIC_HOST: &str = "api.anthropic.com";
/// The only Anthropic path asked for cache diagnostics.
const ANTHROPIC_PATH: &str = "/v1/messages";
/// The only OpenAI host asked for cache diagnostics.
const OPENAI_HOST: &str = "api.openai.com";
/// The only OpenAI path asked for cache diagnostics.
const OPENAI_PATH: &str = "/v1/responses";
const ANTHROPIC_PROVIDER: &str = "anthropic";
const OPENAI_PROVIDER: &str = "openai";

/// Maximum accepted length of a provider response id reused for diagnostics.
const MAX_RESPONSE_ID_LEN: usize = 128;

/// Maximum age of a stored comparison response id eligible for reuse.
const COMPARISON_ID_TTL: Duration = Duration::from_secs(60 * 60);

/// Headers whose values scope a request's credential/org identity. Hashed
/// with a process-local random key; raw header values are never retained.
const CREDENTIAL_HEADERS: [&str; 5] = [
    "authorization",
    "x-api-key",
    "openai-organization",
    "openai-project",
    "anthropic-organization",
];

/// Sessions whose previous call is remembered; the least recent is dropped.
const REMEMBERED_SESSIONS: NonZeroUsize = match NonZeroUsize::new(4096) {
    Some(sessions) => sessions,
    None => NonZeroUsize::MIN,
};

/// Tokens a call may read short of the comparable prompt length and still
/// count as a hit: providers cache in blocks (OpenAI rounds down to 128
/// tokens on older models) and the last block of a prompt can stay unwritten.
const PARTIAL_MISS_TOLERANCE: u64 = 1024;

static NEXT_CALL_SEQUENCE: AtomicU64 = AtomicU64::new(1);
static CREDENTIAL_HASH_STATE: LazyLock<RandomState> = LazyLock::new(RandomState::new);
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

/// Official provider endpoints that accept and return prompt cache
/// diagnostics. Both recording a comparison id / provider diagnosis and
/// reusing a comparison id require the exact same official HTTPS endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum DiagnosticEndpoint {
    AnthropicMessages,
    OpenAiResponses,
}

impl DiagnosticEndpoint {
    pub(super) fn from_request<B>(
        provider: &str,
        protocol: WireProtocol,
        request: &Request<B>,
    ) -> Option<Self> {
        let uri = request.uri();
        if uri.scheme_str() != Some("https")
            || !matches!(uri.port_u16(), None | Some(443))
            || uri.query().is_some()
        {
            return None;
        }
        match (protocol, provider, uri.host(), uri.path()) {
            (WireProtocol::Anthropic, ANTHROPIC_PROVIDER, Some(ANTHROPIC_HOST), ANTHROPIC_PATH) => {
                Some(Self::AnthropicMessages)
            }
            (WireProtocol::Responses, OPENAI_PROVIDER, Some(OPENAI_HOST), OPENAI_PATH) => {
                Some(Self::OpenAiResponses)
            }
            _ => None,
        }
    }
}

/// Opaque binding of a comparison id to the transport client instance and
/// credential headers that produced it. Raw credentials are never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct CredentialScope {
    client_scope: u64,
    header_fingerprint: u64,
}

impl CredentialScope {
    pub(super) fn of(client_scope: u64, headers: &HeaderMap) -> Self {
        let mut hasher = CREDENTIAL_HASH_STATE.build_hasher();
        for name in CREDENTIAL_HEADERS {
            hasher.write_usize(name.len());
            hasher.write(name.as_bytes());
            let mut count = 0usize;
            for value in headers.get_all(name) {
                let bytes = value.as_bytes();
                hasher.write_usize(bytes.len());
                hasher.write(bytes);
                count += 1;
            }
            hasher.write_usize(count);
        }
        Self {
            client_scope,
            header_fingerprint: hasher.finish(),
        }
    }
}

/// Validate a provider response id before recording or reusing it for
/// cache-miss comparison.
pub(super) fn valid_response_id(endpoint: DiagnosticEndpoint, id: &str) -> bool {
    if id.is_empty() || id.len() > MAX_RESPONSE_ID_LEN {
        return false;
    }
    let prefix = match endpoint {
        DiagnosticEndpoint::AnthropicMessages => "msg_",
        DiagnosticEndpoint::OpenAiResponses => "resp_",
    };
    let Some(rest) = id.strip_prefix(prefix) else {
        return false;
    };
    !rest.is_empty()
        && rest
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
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
    provider: String,
    protocol: WireProtocol,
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
    fn of(provider: &str, protocol: WireProtocol, model: &str, body: &Value) -> Self {
        let (tools, system, history) = match protocol {
            WireProtocol::Anthropic => (
                hash_anthropic_tools(body.get("tools"), body.get("tool_choice")),
                hash_anthropic_system(body.get("system")),
                items(body.get("messages"))
                    .map(hash_anthropic_message)
                    .collect(),
            ),
            WireProtocol::Gemini => (
                hash_values([
                    body.get("tools"),
                    body.get("tool_choice"),
                    body.get("toolConfig"),
                ]),
                hash_values([body.get("systemInstruction")]),
                items(body.get("contents")).map(hash_value).collect(),
            ),
            WireProtocol::Responses | WireProtocol::ChatCompletions => {
                let mut system_items = Vec::new();
                let mut history_items = Vec::new();
                system_items.extend(body.get("instructions"));
                let conversation = if protocol == WireProtocol::Responses {
                    body.get("input")
                } else {
                    body.get("messages")
                };
                match conversation {
                    Some(value @ Value::String(_)) if protocol == WireProtocol::Responses => {
                        history_items.push(value);
                    }
                    _ => {
                        // System and developer items that lead the conversation are
                        // the system prompt; any later one is part of the history.
                        let mut leading = true;
                        for item in items(conversation) {
                            let role = item.get("role").and_then(Value::as_str);
                            leading = leading && matches!(role, Some("system" | "developer"));
                            if leading {
                                system_items.push(item);
                            } else {
                                history_items.push(item);
                            }
                        }
                    }
                }
                (
                    hash_values([
                        body.get("tools"),
                        body.get("tool_choice"),
                        body.get("toolConfig"),
                    ]),
                    hash_values(system_items.into_iter().map(Some)),
                    history_items.into_iter().map(hash_value).collect(),
                )
            }
        };
        Self {
            provider: provider.to_owned(),
            protocol,
            model: model.to_owned(),
            tier: hash_values([body.get("service_tier"), body.get("speed")]),
            effort: hash_values([
                body.get("reasoning"),
                body.get("reasoning_effort"),
                body.get("thinking"),
                body.get("output_config"),
                body.pointer("/generationConfig/thinkingConfig"),
            ]),
            tools,
            system,
            history,
            sections: PROMPT_SECTIONS.try_with(Arc::clone).ok(),
        }
    }

    /// Whether two calls targeted the same provider, wire protocol, and model.
    fn same_target(&self, other: &Self) -> bool {
        self.provider == other.provider
            && self.protocol == other.protocol
            && self.model == other.model
    }

    /// What changed since `previous`, in the order a cache prefix reads.
    fn changed_since(&self, previous: &Self) -> DerivedCacheMiss {
        if !self.same_target(previous) {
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

    /// The first system prompt section whose hash or presence differs from
    /// `previous`'s. When a middle section is removed, names the removed
    /// section rather than the unchanged section that shifted into its slot.
    fn changed_section(&self, previous: &Self) -> Option<&'static str> {
        let (Some(current), Some(previous)) = (&self.sections, &previous.sections) else {
            return None;
        };
        if let Some((index, (cur, prev))) = current
            .iter()
            .zip(previous.iter())
            .enumerate()
            .find(|(_, (cur, prev))| cur != prev)
        {
            if cur.section == prev.section {
                return Some(cur.section.into());
            }
            let prev_removed = !current[index..]
                .iter()
                .any(|section| section.section == prev.section);
            return Some(if prev_removed {
                prev.section.into()
            } else {
                cur.section.into()
            });
        }
        current
            .get(previous.len())
            .or_else(|| previous.get(current.len()))
            .map(|section| section.section.into())
    }
}

/// A validated provider response id bound to the official endpoint, model,
/// and credential scope that issued it, with a finite TTL.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ComparisonReference {
    endpoint: DiagnosticEndpoint,
    credential: CredentialScope,
    model: String,
    response_id: String,
    recorded_at: Instant,
}

impl ComparisonReference {
    fn is_fresh(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.recorded_at) <= COMPARISON_ID_TTL
    }
}

/// The last call of a lineage, kept to compare the next one with.
#[derive(Debug, Clone)]
struct PreviousCall {
    /// Monotonic start sequence; an older in-flight call completing late never
    /// overwrites a newer call's baseline while that newer entry remains in
    /// the LRU.
    sequence: u64,
    shape: RequestShape,
    /// Validated provider response id bound to its official endpoint and
    /// credential scope.
    comparison: Option<ComparisonReference>,
    /// Every prompt token it sent, cached or not.
    prompt_tokens: u64,
}

/// One metered call's cache comparison, from request to response.
pub(super) struct CacheProbe {
    lineage: Lineage,
    sequence: u64,
    endpoint: Option<DiagnosticEndpoint>,
    credential: CredentialScope,
    shape: RequestShape,
    previous: Option<PreviousCall>,
    /// The exact comparison reference attached to the outgoing request, when
    /// one was sent (`None` for Anthropic's null-id opt-in or when no
    /// diagnostics field was added).
    sent_comparison: Option<ComparisonReference>,
    /// Set when the provider rejected the diagnostics-injected request with a
    /// confirmed pre-execution HTTP 400/422 and we retried with the original
    /// unmutated body.
    diagnostics_rejected: bool,
}

impl CacheProbe {
    /// Reduce the request to its shape, find the previous call of its
    /// lineage, and record the conversation hashes on the current (model
    /// call) span.
    pub(super) fn start(
        provider: &str,
        protocol: WireProtocol,
        model: &str,
        context: &MeteringContext,
        endpoint: Option<DiagnosticEndpoint>,
        credential: CredentialScope,
        body: &Value,
    ) -> Self {
        let lineage = Lineage::of(context);
        let sequence = NEXT_CALL_SEQUENCE.fetch_add(1, Ordering::SeqCst);
        let shape = RequestShape::of(provider, protocol, model, body);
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
            sequence,
            endpoint,
            credential,
            shape,
            previous,
            sent_comparison: None,
            diagnostics_rejected: false,
        }
    }

    /// Official endpoint targeted by this request, if any.
    pub(super) fn endpoint(&self) -> Option<DiagnosticEndpoint> {
        self.endpoint
    }

    /// Official endpoint eligible for response-side diagnostic parsing; `None`
    /// after falling back to an unmutated request without diagnostics.
    pub(super) fn response_endpoint(&self) -> Option<DiagnosticEndpoint> {
        if self.diagnostics_rejected {
            None
        } else {
            self.endpoint
        }
    }

    /// Invalidate the lineage's stored comparison reference after a confirmed
    /// pre-execution diagnostics rejection, only if a non-null reference was
    /// sent and the lineage still holds that exact rejected reference.
    pub(super) fn mark_diagnostics_rejected(&mut self) {
        self.diagnostics_rejected = true;
        let Some(rejected) = &self.sent_comparison else {
            return;
        };
        if let Ok(mut calls) = PREVIOUS_CALLS.lock()
            && let Some(entry) = calls.peek_mut(&self.lineage)
            && entry.comparison.as_ref() == Some(rejected)
        {
            entry.comparison = None;
        }
    }

    /// Ask the provider to diagnose a miss against the previous response of
    /// the same lineage, official endpoint, credential scope, and model.
    /// Returns whether `body` changed.
    pub(super) fn request_diagnostics(&mut self, body: &mut Value) -> bool {
        let Some(endpoint) = self.endpoint else {
            return false;
        };
        let now = Instant::now();
        let matched = self
            .previous
            .as_ref()
            .and_then(|previous| previous.comparison.as_ref())
            .filter(|reference| {
                reference.endpoint == endpoint
                    && reference.credential == self.credential
                    && reference.model == self.shape.model
                    && reference.is_fresh(now)
                    && valid_response_id(endpoint, &reference.response_id)
            })
            .cloned();
        let Some(object) = body.as_object_mut() else {
            return false;
        };
        match endpoint {
            // Anthropic keeps a fingerprint only of requests that carry the
            // object, so the first call of a lineage opts in with a null id.
            DiagnosticEndpoint::AnthropicMessages => {
                if object.contains_key("diagnostics") {
                    return false;
                }
                let previous_id = matched
                    .as_ref()
                    .map(|reference| reference.response_id.as_str());
                object.insert(
                    "diagnostics".to_owned(),
                    json!({ "previous_message_id": previous_id }),
                );
                self.sent_comparison = matched;
                true
            }
            DiagnosticEndpoint::OpenAiResponses => {
                let Some(reference) = matched else {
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
                    Value::from(reference.response_id.clone()),
                );
                self.sent_comparison = Some(reference);
                true
            }
        }
    }

    /// Diagnose the call from its response, record it on `span`, and keep
    /// the call as its lineage's previous one if no newer call already landed.
    pub(super) fn finish(self, facts: &Facts, span: &tracing::Span) -> CallDiagnostics {
        let service_tier = facts
            .diagnostic_service_tier()
            .and_then(|tier| tier.parse::<ServiceTier>().ok());
        if let Some(tier) = service_tier {
            span.set_str(attr::MACRO_RESPONSE_SERVICE_TIER, tier.as_str());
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
        if prompt_tokens == 0 || !facts.cache_read_reported() {
            return CallDiagnostics {
                service_tier,
                prompt_cache: None,
            };
        }
        let comparable_previous = self
            .previous
            .as_ref()
            .filter(|previous| self.shape.same_target(&previous.shape));
        let outcome = if read == 0 {
            PromptCacheOutcome::Miss
        } else if let Some(previous) = comparable_previous
            && read.saturating_add(PARTIAL_MISS_TOLERANCE)
                < previous.prompt_tokens.min(prompt_tokens)
        {
            PromptCacheOutcome::PartialMiss
        } else {
            PromptCacheOutcome::Hit
        };
        let (derived_reason, changed_section) = match (&self.previous, outcome) {
            (_, PromptCacheOutcome::Hit) => (None, None),
            (None, _) => (Some(DerivedCacheMiss::FirstCall), None),
            (Some(previous), _) => {
                let reason = self.shape.changed_since(&previous.shape);
                let section = (reason == DerivedCacheMiss::SystemChanged)
                    .then(|| self.shape.changed_section(&previous.shape))
                    .flatten();
                (Some(reason), section)
            }
        };
        let active_endpoint = self.response_endpoint();
        let diagnosis = PromptCacheDiagnosis {
            outcome,
            provider_reason: active_endpoint.and(facts.provider_cache_miss),
            derived_reason,
            changed_section,
        };
        span.set_str(attr::MACRO_PROMPT_CACHE_OUTCOME, outcome.as_str());
        if let Some(reason) = diagnosis.provider_reason {
            span.set_str(attr::MACRO_PROMPT_CACHE_PROVIDER_REASON, reason.as_str());
        }
        if let Some(reason) = derived_reason {
            span.set_str(attr::MACRO_PROMPT_CACHE_DERIVED_REASON, reason.as_str());
        }
        if let Some(section) = changed_section {
            span.set_str(attr::MACRO_PROMPT_CACHE_CHANGED_SECTION, section);
        }
        // A failed call cached nothing a later call can count on, and a slow
        // earlier call completing after a newer one must not rewind the baseline.
        if facts.outcome == ProviderOutcome::Succeeded
            && let Ok(mut calls) = PREVIOUS_CALLS.lock()
        {
            let stale = calls
                .peek(&self.lineage)
                .is_some_and(|current| current.sequence >= self.sequence);
            if !stale {
                let recorded_at = Instant::now();
                let comparison = active_endpoint.and_then(|endpoint| {
                    let response_id = facts
                        .response_id
                        .as_deref()
                        .filter(|id| valid_response_id(endpoint, id))?
                        .to_owned();
                    Some(ComparisonReference {
                        endpoint,
                        credential: self.credential,
                        model: self.shape.model.clone(),
                        response_id,
                        recorded_at,
                    })
                });
                calls.put(
                    self.lineage,
                    PreviousCall {
                        sequence: self.sequence,
                        shape: self.shape,
                        comparison,
                        prompt_tokens,
                    },
                );
            }
        }
        CallDiagnostics {
            service_tier,
            prompt_cache: Some(diagnosis),
        }
    }
}

/// The provider's own cache diagnosis in a response from an official endpoint
/// (OpenAI Responses' response object, Anthropic's message), or `None` when it
/// reports none or a hit. Unrecognized reasons collapse to
/// [`ProviderCacheMiss::Unknown`] (`"unknown"`).
pub(super) fn provider_cache_miss(
    endpoint: DiagnosticEndpoint,
    response: &Value,
) -> Option<ProviderCacheMiss> {
    let word = match endpoint {
        // `diagnostics: null` means nothing diverged; a null reason means
        // the comparison had not finished.
        DiagnosticEndpoint::AnthropicMessages => match response
            .get("diagnostics")?
            .as_object()?
            .get("cache_miss_reason")
        {
            Some(Value::Object(reason)) => reason.get("type")?.as_str()?,
            Some(Value::Null) => "pending",
            _ => return None,
        },
        DiagnosticEndpoint::OpenAiResponses => {
            let diagnostics = response.get("prompt_cache_diagnostics")?;
            match diagnostics.get("type")?.as_str()? {
                "cache_hit" => return None,
                "cache_miss" => diagnostics
                    .get("reason")
                    .and_then(Value::as_str)
                    .filter(|reason| !reason.is_empty())
                    .unwrap_or("unknown"),
                other => other,
            }
        }
    };
    word.parse().ok()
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

/// Hash an Anthropic `system` field, stripping `cache_control` only on top-level
/// system block objects.
fn hash_anthropic_system(value: Option<&Value>) -> u64 {
    let mut hasher = DefaultHasher::new();
    match value {
        Some(Value::Array(blocks)) => {
            hasher.write_u8(4);
            hasher.write_usize(blocks.len());
            for block in blocks {
                feed_object_without_cache_control(&mut hasher, block);
            }
        }
        Some(other) => feed(&mut hasher, other),
        None => hasher.write_u8(0xff),
    }
    hasher.finish()
}

/// Hash Anthropic `tools` and `tool_choice`, stripping `cache_control` only on
/// the top level of each tool definition (never inside `input_schema`).
fn hash_anthropic_tools(tools: Option<&Value>, tool_choice: Option<&Value>) -> u64 {
    let mut hasher = DefaultHasher::new();
    match tools {
        Some(Value::Array(defs)) => {
            hasher.write_u8(4);
            hasher.write_usize(defs.len());
            for def in defs {
                feed_object_without_cache_control(&mut hasher, def);
            }
        }
        Some(other) => feed(&mut hasher, other),
        None => hasher.write_u8(0xff),
    }
    match tool_choice {
        Some(choice) => feed(&mut hasher, choice),
        None => hasher.write_u8(0xff),
    }
    hasher.finish()
}

/// Hash one Anthropic message, stripping `cache_control` only at Anthropic
/// protocol breakpoint locations: the message object, its `content` block
/// objects, and nested block objects inside a `tool_result` block's `content`
/// array. Payloads such as `tool_use.input` are hashed verbatim.
fn hash_anthropic_message(message: &Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    match message {
        Value::Object(object) => {
            hasher.write_u8(5);
            for (key, value) in object {
                if key == "cache_control" {
                    continue;
                }
                hasher.write_usize(key.len());
                hasher.write(key.as_bytes());
                if key == "content"
                    && let Value::Array(blocks) = value
                {
                    hasher.write_u8(4);
                    hasher.write_usize(blocks.len());
                    for block in blocks {
                        feed_anthropic_content_block(&mut hasher, block);
                    }
                } else {
                    feed(&mut hasher, value);
                }
            }
            hasher.write_u8(6);
        }
        other => feed(&mut hasher, other),
    }
    hasher.finish()
}

fn feed_anthropic_content_block(hasher: &mut DefaultHasher, block: &Value) {
    let Value::Object(object) = block else {
        feed(hasher, block);
        return;
    };
    let is_tool_result = object.get("type").and_then(Value::as_str) == Some("tool_result");
    hasher.write_u8(5);
    for (key, value) in object {
        if key == "cache_control" {
            continue;
        }
        hasher.write_usize(key.len());
        hasher.write(key.as_bytes());
        if is_tool_result
            && key == "content"
            && let Value::Array(nested) = value
        {
            hasher.write_u8(4);
            hasher.write_usize(nested.len());
            for item in nested {
                feed_object_without_cache_control(hasher, item);
            }
        } else {
            feed(hasher, value);
        }
    }
    hasher.write_u8(6);
}

fn feed_object_without_cache_control(hasher: &mut DefaultHasher, value: &Value) {
    let Value::Object(object) = value else {
        feed(hasher, value);
        return;
    };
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

/// Hash a JSON value's structure and text verbatim.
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
