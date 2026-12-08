//! Rig 0.41's public HTTP extension point. Its completion stream's inner stream
//! is private, and accepted-turn hooks miss invalid-tool recovery. Intercepting
//! each send here also accounts for `GenericEventSource` reconnect executions.
//! No GenAI spans or aggregate analytics are emitted by this adapter; it only
//! adds the provider's stop reason to Rig's streaming span, which Rig drops,
//! logs responses that mean Macro's provider account is suspended or out of
//! credit ([`genai_telemetry::provider_account`]), and drops interim usage
//! from Gemini streams so Rig's span records the final counts
//! ([`interim_usage`]).

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use bytes::Bytes;
use futures::StreamExt;
use genai_telemetry::{GenAiSpanExt as _, attr};
use rig_core::http_client::{
    self, HeaderValue, HttpClientExt, LazyBody, MultipartForm, Request, Response, StreamingResponse,
};
use serde_json::Value;
use {
    ai_usage_core::financial::ProviderModel, ai_usage_core::financial::ProviderOutcome,
    ai_usage_core::financial::ProviderRequestId, ai_usage_core::financial::TrustedTokenUsage,
    ai_usage_core::financial::UnresolvedReason, ai_usage_core::financial::UsageEvidence,
};

use super::gemini_replay::{Capture as GeminiReplayCapture, GeminiReplaySession};
use super::metering::{Attempt, MeteringContext, MeteringError, WireProtocol};
use ai_usage_core::CallDiagnostics;
use prompt_cache::{CacheProbe, CredentialScope, DiagnosticEndpoint};

mod interim_usage;
pub mod passthrough;
mod prompt_cache;

pub(crate) use prompt_cache::with_prompt_sections;
#[cfg(test)]
mod test;

/// Maximum time to drain a provider execution after its consumer disappears.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(300);
/// Bound transient SSE parsing memory; never retain or journal model content.
const MAX_EVENT_BYTES: usize = 1024 * 1024;

static NEXT_CLIENT_SCOPE: AtomicU64 = AtomicU64::new(1);

fn next_client_scope() -> u64 {
    NEXT_CLIENT_SCOPE.fetch_add(1, Ordering::Relaxed)
}

/// HTTP adapter installed when building a Rig provider client. Attribution is
/// obtained from the request scope, never stored on this shared client.
#[derive(Debug, Clone)]
pub struct MeteredHttpClient<H = http_client::ReqwestClient> {
    inner: H,
    provider: String,
    protocol: WireProtocol,
    /// Opaque token tying cache-miss comparison ids to this client instance
    /// (and thus its configured credentials/endpoint).
    client_scope: u64,
    /// Whether the key is Macro's own, so a suspended or out-of-credit
    /// response is a Macro outage worth alerting on.
    macro_account: bool,
    /// The dedicated Gemini 4 credential and the models it may serve.
    gemini_4: Option<(HeaderValue, &'static [&'static str])>,
    /// Private signature replay for one Gemini turn. While set, Rig never
    /// sees provider signatures, unparsed events, or provider error bodies.
    gemini_replay: Option<GeminiReplaySession>,
}

/// Puts the tier and effort the provider actually receives on the model-call
/// span (Rig's), so a trace shows what a session's settings turned into.
fn record_request_settings(span: &tracing::Span, protocol: WireProtocol, body: &Value) {
    let openai = matches!(
        protocol,
        WireProtocol::Responses | WireProtocol::ChatCompletions
    );
    if let Some(tier) = body
        .get("service_tier")
        .and_then(Value::as_str)
        .filter(|_| openai)
    {
        span.set_str(attr::OPENAI_REQUEST_SERVICE_TIER, tier);
    }
    if let Some(speed) = body.get("speed").and_then(Value::as_str) {
        span.set_str(attr::MACRO_REQUEST_SPEED, speed);
    }
    let effort = body
        .pointer("/reasoning/effort")
        .or_else(|| body.pointer("/output_config/effort"))
        .or_else(|| body.get("reasoning_effort"))
        .and_then(Value::as_str);
    if let Some(effort) = effort {
        span.set_str(attr::MACRO_REQUEST_REASONING_EFFORT, effort);
    }
}

// Required by Rig's CompletionModel bounds, even for explicitly built clients.
// An unconfigured default must fail closed for activated traffic.
impl<H: Default> Default for MeteredHttpClient<H> {
    fn default() -> Self {
        Self::new(H::default(), "", WireProtocol::Responses)
    }
}

impl<H> MeteredHttpClient<H> {
    /// Wrap a transport with no hidden execution retries. Rig retries above this
    /// boundary are supported; retries inside `inner` would bypass authorization.
    pub fn new(inner: H, provider: impl Into<String>, protocol: WireProtocol) -> Self {
        Self {
            inner,
            provider: provider.into(),
            protocol,
            client_scope: next_client_scope(),
            macro_account: true,
            gemini_4: None,
            gemini_replay: None,
        }
    }

    /// This client authenticating with an agent's own key: its account
    /// failures are the agent owner's billing, not a Macro outage.
    pub fn with_agent_api_key(mut self) -> Self {
        self.macro_account = false;
        self.client_scope = next_client_scope();
        self
    }

    /// Restrict this Gemini transport to Neon and Carbon, using header auth.
    pub(super) fn with_gemini_4_key(
        mut self,
        key: HeaderValue,
        models: &'static [&'static str],
    ) -> Self {
        self.gemini_4 = Some((key, models));
        self
    }

    /// Run one Gemini turn's requests through private signature replay.
    pub(super) fn with_gemini_replay(mut self, replay: GeminiReplaySession) -> Self {
        self.gemini_replay = Some(replay);
        self
    }

    fn private(&self) -> bool {
        self.gemini_replay.is_some()
    }

    /// Log a response that means Macro's account with the provider is
    /// suspended or out of credit (see [`genai_telemetry::provider_account`]).
    fn report_account_failure<T>(&self, result: &http_client::Result<T>) {
        if !self.macro_account {
            return;
        }

        if let Err(http_client::Error::InvalidStatusCodeWithMessage(status, body)) = result {
            genai_telemetry::provider_account::report_provider_error(
                &self.provider,
                Some(status.as_u16()),
                body,
            );
        }
    }

    fn private_error(&self, error: http_client::Error) -> http_client::Error {
        if !self.private() {
            return error;
        }
        sanitize_gemini_error(error)
    }

    async fn prepare(
        &self,
        mut request: Request<Bytes>,
    ) -> http_client::Result<(
        Request<Bytes>,
        Option<(Attempt, CacheProbe, Option<Request<Bytes>>)>,
    )> {
        if let Some((key, models)) = &self.gemini_4 {
            super::gemini::authorize_gemini_4_request(&mut request, key, models)
                .ok_or_else(|| http_error(MeteringError::Unsupported))?;
        }
        let mut sent = serde_json::from_slice::<Value>(request.body()).ok();
        if let Some(replay) = &self.gemini_replay {
            let body = sent
                .as_mut()
                .ok_or_else(|| http_error(MeteringError::Unsupported))?;
            let applied = replay.apply(body);
            let span = tracing::Span::current();
            span.set_i64(
                attr::MACRO_GEMINI_REPLAY_RESTORED,
                i64::try_from(applied.restored).unwrap_or(i64::MAX),
            );
            span.set_i64(
                attr::MACRO_GEMINI_REPLAY_UNSIGNED,
                i64::try_from(applied.unsigned).unwrap_or(i64::MAX),
            );
            *request.body_mut() = serde_json::to_vec(body)
                .map_err(|_| http_error(MeteringError::Unsupported))?
                .into();
            request.headers_mut().remove("content-length");
        }
        if let Some(body) = &sent {
            record_request_settings(&tracing::Span::current(), self.protocol, body);
        }
        if self.protocol == WireProtocol::Anthropic
            && sent
                .as_ref()
                .is_some_and(|body| body.get("speed").is_some_and(|speed| speed == "fast"))
        {
            let beta = "fast-mode-2026-02-01";
            let existing = request
                .headers()
                .get("anthropic-beta")
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default();
            if !existing.split(',').any(|value| value.trim() == beta) {
                let value = if existing.is_empty() {
                    beta.to_owned()
                } else {
                    format!("{existing},{beta}")
                };
                request.headers_mut().insert(
                    "anthropic-beta",
                    value
                        .parse()
                        .map_err(|_| http_error(MeteringError::Unsupported))?,
                );
            }
        }
        let Some(context) = MeteringContext::current().filter(MeteringContext::enabled) else {
            return Ok((request, None));
        };
        let parsed = (|| {
            let body = sent.ok_or(MeteringError::Unsupported)?;
            let model = if self.protocol == WireProtocol::Gemini {
                request
                    .uri()
                    .path()
                    .split_once("/models/")
                    .and_then(|(_, model)| model.split_once(':').map(|(model, _)| model))
            } else {
                body.get("model").and_then(Value::as_str)
            }
            .ok_or(MeteringError::Unsupported)?;
            let model = ProviderModel::new(self.provider.clone(), model)?;
            Ok::<_, MeteringError>((body, model))
        })();
        let (mut body, model) = match parsed {
            Ok(parsed) => parsed,
            Err(error) if !context.activated() && !context.records_per_call() => {
                tracing::error!(error = ?error, "cannot identify provider attempt; observation not persisted");
                return Ok((request, None));
            }
            Err(error) => return Err(http_error(error)),
        };
        let model_name = model.model().to_owned();
        let attempt = context
            .begin(model, self.protocol, &mut body)
            .await
            .map_err(http_error)?;
        let endpoint = DiagnosticEndpoint::from_request(&self.provider, self.protocol, &request);
        let credential = CredentialScope::of(self.client_scope, request.headers());
        let mut cache = CacheProbe::start(
            &self.provider,
            self.protocol,
            &model_name,
            &context,
            endpoint,
            credential,
            &body,
        );
        let pre_diagnostics_body = if endpoint.is_some() {
            if context.activated() {
                Some(Bytes::from(
                    serde_json::to_vec(&body)
                        .map_err(|_| http_error(MeteringError::Unsupported))?,
                ))
            } else {
                Some(request.body().clone())
            }
        } else {
            None
        };
        let diagnosed = cache.request_diagnostics(&mut body);
        if !context.activated() && !diagnosed {
            // Preserve the exact body and headers, including all request budgets.
            return Ok((request, Some((attempt, cache, None))));
        }
        let fallback = if diagnosed {
            pre_diagnostics_body
                .and_then(|bytes| build_fallback_request(&request, bytes, context.activated()))
        } else {
            None
        };
        let (parts, _) = request.into_parts();
        let mut request = Request::from_parts(
            parts,
            Bytes::from(
                serde_json::to_vec(&body).map_err(|_| http_error(MeteringError::Unsupported))?,
            ),
        );
        // The adapter changed max tokens or asked for cache diagnostics; let
        // the transport compute the length.
        request.headers_mut().remove("content-length");
        Ok((request, Some((attempt, cache, fallback))))
    }
}

fn build_fallback_request(
    request: &Request<Bytes>,
    body: Bytes,
    drop_content_length: bool,
) -> Option<Request<Bytes>> {
    let mut builder = Request::builder()
        .method(request.method().clone())
        .uri(request.uri().clone())
        .version(request.version());
    if let Some(headers) = builder.headers_mut() {
        *headers = request.headers().clone();
        if drop_content_length {
            headers.remove("content-length");
        }
    }
    builder.body(body).ok()
}

fn is_pre_execution_rejection_status(status: u16) -> bool {
    matches!(status, 400 | 422)
}

/// Positive-evidence predicate for a pre-execution provider validation
/// rejection of the injected diagnostics field:
/// - Response body parses as a JSON object with no non-null `usage` field.
/// - `error.type == "invalid_request_error"`.
/// - When `error.param` is a non-empty string, it must exactly match one of
///   the injected parameter paths for `endpoint` (never falling through to
///   `error.message` when `error.param` names another field).
/// - Only when `error.param` is absent or null, `error.message` must contain a
///   qualified field reference (never bare prose like `"Tool named diagnostics"`).
fn is_diagnostics_rejection_body(endpoint: DiagnosticEndpoint, bytes: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return false;
    };
    let Some(root) = value.as_object() else {
        return false;
    };
    if root.get("usage").is_some_and(|usage| !usage.is_null())
        || value
            .pointer("/response/usage")
            .is_some_and(|usage| !usage.is_null())
        || value
            .pointer("/message/usage")
            .is_some_and(|usage| !usage.is_null())
    {
        return false;
    }
    let Some(Value::Object(error)) = root.get("error") else {
        return false;
    };
    if error.get("type").and_then(Value::as_str) != Some("invalid_request_error") {
        return false;
    }
    let exact_params: &[&str] = match endpoint {
        DiagnosticEndpoint::OpenAiResponses => &[
            "prompt_cache_options",
            "prompt_cache_options.comparison_response_id",
            "comparison_response_id",
        ],
        DiagnosticEndpoint::AnthropicMessages => &[
            "diagnostics",
            "diagnostics.previous_message_id",
            "previous_message_id",
        ],
    };
    match error.get("param") {
        Some(Value::String(param)) if !param.is_empty() => {
            return exact_params.contains(&param.as_str());
        }
        Some(Value::Null) | None => {}
        Some(_) => return false,
    }
    let message_refs: &[&str] = match endpoint {
        DiagnosticEndpoint::OpenAiResponses => &["prompt_cache_options", "comparison_response_id"],
        DiagnosticEndpoint::AnthropicMessages => &[
            "previous_message_id",
            "\"diagnostics\"",
            "'diagnostics'",
            "diagnostics:",
            "diagnostics.",
        ],
    };
    error
        .get("message")
        .and_then(Value::as_str)
        .is_some_and(|text| message_refs.iter().any(|token| text.contains(token)))
}

fn diagnostics_rejection_from_error(
    error: &http_client::Error,
    endpoint: Option<DiagnosticEndpoint>,
) -> Option<u16> {
    let endpoint = endpoint?;
    match error {
        http_client::Error::InvalidStatusCodeWithMessage(status, body)
            if is_pre_execution_rejection_status(status.as_u16())
                && is_diagnostics_rejection_body(endpoint, body.as_bytes()) =>
        {
            Some(status.as_u16())
        }
        _ => None,
    }
}

fn http_error(error: MeteringError) -> http_client::Error {
    http_client::Error::Instance(Box::new(error))
}

fn sanitize_gemini_error(error: http_client::Error) -> http_client::Error {
    match error {
        http_client::Error::InvalidStatusCode(status)
        | http_client::Error::InvalidStatusCodeWithMessage(status, _) => {
            http_client::Error::InvalidStatusCode(status)
        }
        http_client::Error::StreamEnded => http_client::Error::StreamEnded,
        http_client::Error::Instance(error) => error.downcast::<MeteringError>().map_or_else(
            |_| http_error(MeteringError::Stopped),
            |error| http_client::Error::Instance(error),
        ),
        _ => http_error(MeteringError::Stopped),
    }
}

fn gemini_finish_reason_is_known(reason: &str) -> bool {
    use rig_core::providers::gemini::completion::gemini_api_types::FinishReason;
    serde_json::from_value::<FinishReason>(Value::from(reason)).is_ok()
}

fn request_id(headers: &http_client::HeaderMap) -> Option<ProviderRequestId> {
    ["request-id", "x-request-id", "x-goog-request-id"]
        .into_iter()
        .find_map(|name| {
            headers
                .get(name)
                .and_then(|id| id.to_str().ok())
                .and_then(|id| ProviderRequestId::new(id).ok())
        })
}

impl<H: HttpClientExt + Clone + 'static> HttpClientExt for MeteredHttpClient<H> {
    fn send<T, U>(
        &self,
        request: Request<T>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
    where
        T: Into<Bytes> + Send,
        U: From<Bytes> + Send + 'static,
    {
        let client = self.clone();
        let request = request.map(Into::into);
        let context = MeteringContext::current();
        // Rig sends from inside its `chat` span: the model call this is.
        let call_span = tracing::Span::current();
        async move {
            let reporter = client.clone();
            let result = MeteringContext::carry(context, async move {
                let (request, attempt) = client.prepare(request).await?;
                let Some((attempt, mut cache, fallback)) = attempt else {
                    return client.inner.send(request).await;
                };
                // Complete the provider/evidence exchange independently of caller
                // cancellation, before Rig can reject tool arguments or JSON.
                let (caller_alive, cancelled) = tokio::sync::oneshot::channel::<()>();
                let result = tokio::spawn(async move {
                    let result = drain_after_cancellation(
                        async {
                            let first = match client.inner.send::<_, Bytes>(request).await {
                                Ok(response) => {
                                    let (parts, body) = response.into_parts();
                                    Ok((parts, body.await?))
                                }
                                Err(error) => Err(error),
                            };
                            let rejection = match &first {
                                Ok((parts, bytes))
                                    if is_pre_execution_rejection_status(parts.status.as_u16())
                                        && cache.endpoint().is_some_and(|endpoint| {
                                            is_diagnostics_rejection_body(endpoint, bytes)
                                        }) =>
                                {
                                    Some(parts.status.as_u16())
                                }
                                Err(error) => {
                                    diagnostics_rejection_from_error(error, cache.endpoint())
                                }
                                _ => None,
                            };
                            if let (Some(fallback_req), Some(status)) = (fallback, rejection) {
                                cache.mark_diagnostics_rejected();
                                tracing::warn!(
                                    provider = %client.provider,
                                    status,
                                    "provider rejected cache diagnostics; retrying once without diagnostics"
                                );
                                let response = client.inner.send::<_, Bytes>(fallback_req).await?;
                                let (parts, body) = response.into_parts();
                                return Ok::<_, http_client::Error>((parts, body.await?));
                            }
                            first
                        },
                        cancelled,
                    )
                    .await;
                    match result {
                        Ok(Ok((parts, bytes))) => {
                            let mut facts = Facts::new(
                                attempt.protocol,
                                attempt.zero_usage_is_missing,
                                request_id(&parts.headers),
                            )
                            .with_diagnostic_endpoint(cache.response_endpoint());
                            facts.response(&bytes);
                            let pricing =
                                attempt.record_cost(facts.evidence(), facts.delivered_speed());
                            let diagnostics = cache.finish(&facts, &call_span);
                            let finalized = attempt
                                .finish(
                                    facts.outcome,
                                    facts.evidence(),
                                    facts.request_id,
                                    diagnostics,
                                )
                                .await;
                            pricing.and(finalized).map_err(http_error)?;
                            let body: LazyBody<U> = Box::pin(async move { Ok(U::from(bytes)) });
                            Ok(Response::from_parts(parts, body))
                        }
                        other => {
                            let error = match other {
                                Ok(Err(error)) => error,
                                _ => http_error(MeteringError::Stopped),
                            };
                            finish_failure(attempt, &error).await?;
                            Err(error)
                        }
                    }
                })
                .await
                .map_err(|_| http_error(MeteringError::Stopped))?;
                // Keep this guard until the await completes; dropping the caller
                // future instead closes the channel and starts detached draining.
                drop(caller_alive);
                result
            })
            .await;
            reporter.report_account_failure(&result);
            result.map_err(|error| reporter.private_error(error))
        }
    }

    fn send_multipart<U>(
        &self,
        request: Request<MultipartForm>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
    where
        U: From<Bytes> + Send + 'static,
    {
        let context = MeteringContext::current();
        let activated = context.as_ref().is_some_and(MeteringContext::activated);
        if context.as_ref().is_some_and(MeteringContext::enabled) && !activated {
            tracing::warn!("multipart provider attempt is not covered by observational metering");
        }
        let client = self.clone();
        async move {
            if activated || client.gemini_4.is_some() || client.private() {
                return Err(http_error(MeteringError::Unsupported));
            }
            let result = client.inner.send_multipart(request).await;
            client.report_account_failure(&result);
            result
        }
    }

    async fn send_streaming<T>(&self, request: Request<T>) -> http_client::Result<StreamingResponse>
    where
        T: Into<Bytes> + Send,
    {
        let result = self.send_streaming_without_interim_usage(request).await;
        self.report_account_failure(&result);
        result.map_err(|error| self.private_error(error))
    }
}

impl<H: HttpClientExt + Clone + 'static> MeteredHttpClient<H> {
    async fn send_streaming_without_interim_usage<T>(
        &self,
        request: Request<T>,
    ) -> http_client::Result<StreamingResponse>
    where
        T: Into<Bytes> + Send,
    {
        let response = self.send_streaming_metered(request).await?;
        if self.protocol != WireProtocol::Gemini || !response.status().is_success() {
            return Ok(response);
        }
        if self.private()
            && response
                .headers()
                .get("content-type")
                .and_then(|header| header.to_str().ok())
                .is_none_or(|value| {
                    value.split(';').next().map(str::trim) != Some("text/event-stream")
                })
        {
            return Err(http_error(MeteringError::Stopped));
        }
        let (mut parts, body) = response.into_parts();
        if self.private() {
            parts.headers.insert(
                "content-type",
                http_client::HeaderValue::from_static("text/event-stream"),
            );
        }
        Ok(Response::from_parts(
            parts,
            interim_usage::without_interim_usage(
                body,
                self.gemini_replay.clone().map(GeminiReplayCapture::new),
            ),
        ))
    }

    async fn send_streaming_metered<T>(
        &self,
        request: Request<T>,
    ) -> http_client::Result<StreamingResponse>
    where
        T: Into<Bytes> + Send,
    {
        // Rig sends from inside its `chat_streaming` span, so this is the
        // model call the stop reason belongs to.
        let call_span = tracing::Span::current();
        let (request, attempt) = self.prepare(request.map(Into::into)).await?;
        let Some((attempt, mut cache, fallback)) = attempt else {
            return self.inner.send_streaming(request).await;
        };
        let private = self.private();
        let inner = self.inner.clone();
        let provider = self.provider.clone();
        // Keep connection establishment alive too: a timeout after provider
        // execution is unresolved evidence, not permission to release the hold.
        let (caller_alive, cancelled) = tokio::sync::oneshot::channel::<()>();
        let result = tokio::spawn(async move {
            let mut drain_deadline = None;
            let response = drain_after_cancellation(
                async {
                    let first = inner.send_streaming(request).await;
                    let rejection = match &first {
                        Err(error) => diagnostics_rejection_from_error(error, cache.endpoint()),
                        Ok(_) => None,
                    };
                    if let (Some(fallback_req), Some(status)) = (fallback, rejection) {
                        cache.mark_diagnostics_rejected();
                        tracing::warn!(
                            provider = %provider,
                            status,
                            "provider rejected cache diagnostics; retrying once without diagnostics"
                        );
                        return inner.send_streaming(fallback_req).await;
                    }
                    first
                },
                async {
                    let _ = cancelled.await;
                    drain_deadline = Some(tokio::time::Instant::now() + DRAIN_TIMEOUT);
                },
            )
            .await;
            let response = match response {
                Ok(Ok(response)) => response,
                other => {
                    let error = match other {
                        Ok(Err(error)) => error,
                        _ => http_error(MeteringError::Stopped),
                    };
                    finish_failure(attempt, &error).await?;
                    return Err(error);
                }
            };
            let (parts, mut body) = response.into_parts();
            let mut facts = Facts::new(
                attempt.protocol,
                attempt.zero_usage_is_missing,
                request_id(&parts.headers),
            )
            .with_diagnostic_endpoint(cache.response_endpoint());
            let (tx, mut rx) = tokio::sync::mpsc::channel(8);
            tokio::spawn(async move {
                let mut attempt = Some((attempt, cache));
                let mut decoder = SseDecoder::default();
                let drain = async {
                    while let Some(chunk) = body.next().await {
                        match &chunk {
                            Ok(bytes) => {
                                decoder.push(bytes, &mut facts);
                                if facts.terminal
                                    && let Some((attempt, cache)) = attempt.take()
                                {
                                    if let Some(reason) = facts.stop_reason.as_deref()
                                        && (!private || gemini_finish_reason_is_known(reason))
                                    {
                                        call_span
                                            .set_str_array(attr::RESPONSE_FINISH_REASONS, [reason]);
                                    }
                                    let pricing = attempt
                                        .record_cost(facts.evidence(), facts.delivered_speed());
                                    let diagnostics = cache.finish(&facts, &call_span);
                                    let finalized = attempt
                                        .finish(
                                            facts.outcome,
                                            facts.evidence(),
                                            facts.request_id.clone(),
                                            diagnostics,
                                        )
                                        .await;
                                    if let Err(error) = pricing.and(finalized) {
                                        let _ = tx.send(Err(http_error(error))).await;
                                        return;
                                    }
                                }
                            }
                            Err(_) => {
                                let _ = tx.send(chunk).await;
                                break;
                            }
                        }
                        // When Rig rejects an invalid tool call, or the user drops
                        // the stream, continue bounded draining for terminal usage.
                        let _ = tx.send(chunk).await;
                    }
                };
                // Cancellation during connection establishment and body drain
                // share one budget, rather than resetting it after headers.
                let _ = match drain_deadline {
                    Some(deadline) => tokio::time::timeout_at(deadline, drain).await,
                    None => drain_after_cancellation(drain, tx.closed()).await,
                };
                if let Some((attempt, _)) = attempt {
                    let activated = attempt.activated();
                    let result = attempt
                        .finish(
                            ProviderOutcome::Unknown,
                            UsageEvidence::Missing(UnresolvedReason::Interrupted),
                            facts.request_id,
                            CallDiagnostics::default(),
                        )
                        .await;
                    if let Err(error) = result {
                        let _ = tx.send(Err(http_error(error))).await;
                    } else if activated {
                        let _ = tx.send(Err(http_error(MeteringError::Stopped))).await;
                    }
                }
            });
            let stream = async_stream::stream! {
                while let Some(chunk) = rx.recv().await { yield chunk; }
            };
            Ok(Response::from_parts(
                parts,
                Box::pin(stream) as http_client::sse::BoxedStream,
            ))
        })
        .await
        .map_err(|_| http_error(MeteringError::Stopped))?;
        drop(caller_alive);
        result
    }
}

/// Live consumers have no metering deadline. Only detached work is bounded.
async fn drain_after_cancellation<F: Future, C: Future>(
    execution: F,
    cancelled: C,
) -> Result<F::Output, tokio::time::error::Elapsed> {
    tokio::pin!(execution);
    tokio::select! {
        result = &mut execution => Ok(result),
        _ = cancelled => tokio::time::timeout(DRAIN_TIMEOUT, execution).await,
    }
}

/// Rig exposes non-success response bodies through this public error variant.
/// Retain reported usage even when HTTP status prevents SDK response parsing.
async fn finish_failure(attempt: Attempt, error: &http_client::Error) -> http_client::Result<()> {
    let mut facts = Facts::new(attempt.protocol, attempt.zero_usage_is_missing, None);
    let mut outcome = ProviderOutcome::Unknown;
    let mut evidence = UsageEvidence::Missing(UnresolvedReason::Interrupted);
    if let http_client::Error::InvalidStatusCodeWithMessage(_, body) = error {
        facts.response(body.as_bytes());
        outcome = ProviderOutcome::Failed;
        if facts.usage.is_some() {
            evidence = facts.evidence();
        }
    }
    let pricing = attempt.record_cost(evidence, facts.delivered_speed());
    let finalized = attempt
        .finish(
            outcome,
            evidence,
            facts.request_id,
            CallDiagnostics::default(),
        )
        .await;
    pricing.and(finalized).map_err(http_error)
}

/// Raw provider facts: never use Rig's generic Usage defaults, which replace
/// absent counters with zeros and overlap cache/reasoning totals.
struct Facts {
    protocol: WireProtocol,
    endpoint: Option<DiagnosticEndpoint>,
    zero_usage_is_missing: bool,
    request_id: Option<ProviderRequestId>,
    usage: Option<Value>,
    service_tier: Option<String>,
    /// The provider's id for its response (`msg_...`, `resp_...`), captured
    /// only on validated official endpoints after format validation.
    response_id: Option<String>,
    /// The provider's own diagnosis of a prompt cache miss, captured only on
    /// validated official endpoints.
    provider_cache_miss: Option<ai_usage_core::ProviderCacheMiss>,
    /// Why the provider stopped generating, in its own words (`end_turn`,
    /// `refusal`, `max_output_tokens`, `STOP`, ...).
    stop_reason: Option<String>,
    terminal: bool,
    invalid: bool,
    outcome: ProviderOutcome,
}

impl Facts {
    fn new(
        protocol: WireProtocol,
        zero_usage_is_missing: bool,
        request_id: Option<ProviderRequestId>,
    ) -> Self {
        Self {
            protocol,
            endpoint: None,
            zero_usage_is_missing,
            request_id,
            usage: None,
            service_tier: None,
            response_id: None,
            provider_cache_miss: None,
            stop_reason: None,
            terminal: false,
            invalid: false,
            outcome: ProviderOutcome::Succeeded,
        }
    }

    fn with_diagnostic_endpoint(mut self, endpoint: Option<DiagnosticEndpoint>) -> Self {
        self.endpoint = endpoint;
        self
    }

    fn identify(&mut self, value: &Value) {
        if self.request_id.is_none() {
            self.request_id = value
                .get("id")
                .or_else(|| value.get("responseId"))
                .and_then(Value::as_str)
                .and_then(|id| ProviderRequestId::new(id).ok());
        }
    }

    fn response(&mut self, bytes: &[u8]) {
        match serde_json::from_slice::<Value>(bytes) {
            Ok(value) => {
                self.identify(&value);
                self.note_response(&value);
                self.service_tier = value
                    .get("service_tier")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                self.usage = value
                    .get(if self.protocol == WireProtocol::Gemini {
                        "usageMetadata"
                    } else {
                        "usage"
                    })
                    .cloned();
                if value.get("error").is_some_and(|e| !e.is_null())
                    || value.get("status").is_some_and(|s| s == "failed")
                {
                    self.outcome = ProviderOutcome::Failed;
                }
                self.terminal = true;
            }
            Err(_) => self.invalid = true,
        }
    }

    fn event(&mut self, data: &[u8]) {
        if self.terminal {
            return;
        }
        if data == b"[DONE]" {
            // Only a usage-only Chat Completions event is a reliable final
            // snapshot. Earlier per-chunk counters may be incomplete.
            self.usage = None;
            self.terminal = true;
            return;
        }
        let Ok(value) = serde_json::from_slice::<Value>(data) else {
            self.invalid = true;
            return;
        };
        match self.protocol {
            WireProtocol::Anthropic => match value.get("type").and_then(Value::as_str) {
                Some("message_start") => {
                    self.identify(&value["message"]);
                    self.note_response(&value["message"]);
                    self.usage = value.pointer("/message/usage").cloned();
                    if let Some(usage) = self.usage.as_mut().and_then(Value::as_object_mut) {
                        // message_start output is provisional, not final usage.
                        usage.remove("output_tokens");
                    }
                }
                Some("message_delta") => {
                    self.note_stop_reason(value.pointer("/delta/stop_reason"));
                    // Cumulative counters, not deltas. Some endpoints include
                    // zero input/cache placeholders here: preserve start counts.
                    if let Some(update) = value.get("usage").and_then(Value::as_object)
                        && let Some(usage) = self.usage.as_mut().and_then(Value::as_object_mut)
                    {
                        for (key, value) in update {
                            if !value.is_null()
                                && (key == "output_tokens" || value.as_u64() != Some(0))
                            {
                                usage.insert(key.clone(), value.clone());
                            }
                        }
                    }
                }
                Some("message_stop") => self.terminal = true,
                Some("error") => {
                    self.outcome = ProviderOutcome::Failed;
                    self.usage = None;
                    self.terminal = true;
                }
                _ => {}
            },
            WireProtocol::Responses => {
                if let Some(response) = value.get("response") {
                    self.identify(response);
                }
                if matches!(
                    value.get("type").and_then(Value::as_str),
                    Some("response.completed" | "response.incomplete" | "response.failed")
                ) {
                    self.note_response(&value["response"]);
                    self.service_tier = value
                        .pointer("/response/service_tier")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    self.usage = value.pointer("/response/usage").cloned();
                    self.note_stop_reason(
                        value
                            .pointer("/response/incomplete_details/reason")
                            .or_else(|| value.pointer("/response/status")),
                    );
                    self.terminal = true;
                    if value["type"] == "response.failed" {
                        self.outcome = ProviderOutcome::Failed;
                    }
                }
            }
            WireProtocol::ChatCompletions => {
                self.identify(&value);
                self.note_stop_reason(value.pointer("/choices/0/finish_reason"));
                // The include_usage event is a cumulative, final snapshot. A
                // repeated snapshot is never added a second time.
                if value.get("usage").is_some_and(Value::is_object) {
                    self.usage = value.get("usage").cloned();
                    self.terminal = value
                        .get("choices")
                        .and_then(Value::as_array)
                        .is_some_and(Vec::is_empty);
                }
            }
            WireProtocol::Gemini => {
                self.identify(&value);
                if let Some(usage) = value.get("usageMetadata") {
                    self.usage = Some(usage.clone());
                }
                // A blocked prompt ends the answer with no candidates at all.
                let reason = value
                    .pointer("/candidates/0/finishReason")
                    .or_else(|| value.pointer("/promptFeedback/blockReason"));
                if let Some(reason) = reason {
                    self.note_stop_reason(Some(reason));
                    // Earlier chunks are cumulative but not necessarily complete.
                    self.usage = value.get("usageMetadata").cloned();
                    self.terminal = true;
                }
            }
        }
    }

    /// Keep the validated id and cache diagnosis of a response object
    /// (Anthropic's message, OpenAI's response) only on official endpoints.
    fn note_response(&mut self, response: &Value) {
        let Some(endpoint) = self.endpoint else {
            return;
        };
        if let Some(id) = response
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| prompt_cache::valid_response_id(endpoint, id))
        {
            self.response_id = Some(id.to_owned());
        }
        self.provider_cache_miss = prompt_cache::provider_cache_miss(endpoint, response);
    }

    fn note_stop_reason(&mut self, reason: Option<&Value>) {
        if let Some(reason) = reason.and_then(Value::as_str) {
            self.stop_reason = Some(reason.to_owned());
        }
    }

    fn delivered_speed(&self) -> Option<&str> {
        if self.protocol == WireProtocol::Anthropic {
            self.usage
                .as_ref()
                .and_then(|usage| usage.get("speed"))
                .and_then(Value::as_str)
        } else {
            self.service_tier.as_deref()
        }
    }

    /// Served tier for telemetry diagnostics only; falls back to Anthropic's
    /// `usage.service_tier` when `usage.speed` is absent without changing
    /// pricing's [`Self::delivered_speed`].
    fn diagnostic_service_tier(&self) -> Option<&str> {
        self.delivered_speed().or_else(|| {
            (self.protocol == WireProtocol::Anthropic)
                .then(|| {
                    self.usage
                        .as_ref()
                        .and_then(|usage| usage.get("service_tier"))
                        .and_then(Value::as_str)
                })
                .flatten()
        })
    }

    /// Whether the response carried cache-read evidence rather than omitting an
    /// unsupported counter. Billing normalization treats absent optional fields
    /// as zero, while diagnostics suppresses outcomes when an endpoint never
    /// reports cache reads (e.g. Chat Completions without `prompt_tokens_details`).
    /// Gemini uses Proto3 JSON, where zero `cachedContentTokenCount` is omitted
    /// by protocol definition.
    fn cache_read_reported(&self) -> bool {
        let Some(usage) = self.usage.as_ref().and_then(Value::as_object) else {
            return false;
        };
        match self.protocol {
            WireProtocol::Anthropic => usage.contains_key("cache_read_input_tokens"),
            WireProtocol::Responses => usage
                .get("input_tokens_details")
                .and_then(Value::as_object)
                .is_some_and(|details| details.contains_key("cached_tokens")),
            WireProtocol::ChatCompletions => usage
                .get("prompt_tokens_details")
                .and_then(Value::as_object)
                .is_some_and(|details| details.contains_key("cached_tokens")),
            WireProtocol::Gemini => true,
        }
    }

    fn evidence(&self) -> UsageEvidence {
        if self.invalid {
            return UsageEvidence::Missing(UnresolvedReason::UnsupportedDimensions);
        }
        if !self.terminal {
            return UsageEvidence::Missing(UnresolvedReason::Interrupted);
        }
        let Some(usage) = &self.usage else {
            return UsageEvidence::Missing(UnresolvedReason::UsageNotReported);
        };
        match normalize(self.protocol, usage) {
            Some(tokens)
                if !(self.zero_usage_is_missing
                    && tokens == TrustedTokenUsage::from_disjoint(0, 0, 0, 0, 0)) =>
            {
                UsageEvidence::Reported(tokens)
            }
            _ => UsageEvidence::Missing(UnresolvedReason::UnsupportedDimensions),
        }
    }
}

fn count(value: &Value, key: &str) -> Option<u64> {
    value.get(key)?.as_u64()
}

// Omitted optional counters have zero semantics only for reviewed profiles.
// Required totals always retain absence, including SDK zero-default sentinels.
fn optional_count(value: &Value, key: &str) -> Option<u64> {
    match value.as_object()?.get(key) {
        None => Some(0),
        Some(value) => value.as_u64(),
    }
}

// Anthropic models these optional cache fields as nullable as well as omittable.
fn anthropic_optional_count(value: &Value, key: &str) -> Option<u64> {
    if value.get(key).is_some_and(Value::is_null) {
        return Some(0);
    }
    optional_count(value, key)
}

// GPT-6 models split `cache_write_tokens` by cache lifetime. The cache write
// price is the default 30-minute lifetime's; a 12-hour write has no price here.
// The breakdown must sum to the total, or neither count can be trusted.
fn default_retention_writes(details: &Value, cache_written: u64) -> bool {
    let Some(object) = details.as_object() else {
        return false;
    };
    let default = object.get("ttl_30m_tokens").map_or(Some(0), Value::as_u64);
    let others_empty = object
        .iter()
        .all(|(key, value)| key == "ttl_30m_tokens" || value.as_u64() == Some(0));
    others_empty && default == Some(cache_written)
}

fn normalize(protocol: WireProtocol, usage: &Value) -> Option<TrustedTokenUsage> {
    let tokens = match protocol {
        WireProtocol::Anthropic => {
            // Anthropic input excludes cache reads/writes; output already bills
            // thinking at the output rate without a separate reasoning counter.
            if let Some(cache) = usage.get("cache_creation").filter(|cache| !cache.is_null())
                && anthropic_optional_count(cache, "ephemeral_1h_input_tokens")? != 0
            {
                return None;
            }
            Some(TrustedTokenUsage::from_disjoint(
                count(usage, "input_tokens")?,
                count(usage, "output_tokens")?,
                anthropic_optional_count(usage, "cache_read_input_tokens")?,
                anthropic_optional_count(usage, "cache_creation_input_tokens")?,
                0,
            ))
        }
        WireProtocol::Responses | WireProtocol::ChatCompletions => {
            let (input, output, input_details, output_details) =
                if protocol == WireProtocol::Responses {
                    (
                        "input_tokens",
                        "output_tokens",
                        "input_tokens_details",
                        "output_tokens_details",
                    )
                } else {
                    (
                        "prompt_tokens",
                        "completion_tokens",
                        "prompt_tokens_details",
                        "completion_tokens_details",
                    )
                };
            let cached = usage
                .get(input_details)
                .map_or(Some(0), |v| optional_count(v, "cached_tokens"))?;
            let cache_written = usage
                .get(input_details)
                .map_or(Some(0), |v| optional_count(v, "cache_write_tokens"))?;
            let reasoning = usage
                .get(output_details)
                .map_or(Some(0), |v| optional_count(v, "reasoning_tokens"))?;
            // Audio and prediction tokens need different rate provenance.
            for details in [input_details, output_details] {
                if let Some(object) = usage.get(details).and_then(Value::as_object)
                    && object.iter().any(|(key, value)| match key.as_str() {
                        "cached_tokens" | "cache_write_tokens" | "reasoning_tokens" => false,
                        "cache_write_tokens_details" => {
                            !default_retention_writes(value, cache_written)
                        }
                        _ => value.as_u64() != Some(0),
                    })
                {
                    return None;
                }
            }
            TrustedTokenUsage::from_inclusive_totals(
                count(usage, input)?,
                count(usage, output)?,
                cached,
                cache_written,
                reasoning,
            )
            .ok()
        }
        WireProtocol::Gemini => {
            // Gemini candidates EXCLUDE thoughts; prompt INCLUDES cache reads.
            // Server tool-use tokens do not belong to this token-only profile.
            if optional_count(usage, "toolUsePromptTokenCount")? != 0 {
                return None;
            }
            let cached = optional_count(usage, "cachedContentTokenCount")?;
            Some(TrustedTokenUsage::from_disjoint(
                count(usage, "promptTokenCount")?.checked_sub(cached)?,
                // Proto3 JSON leaves a zero out: an answer that wrote nothing
                // (its thinking used the budget, or it was blocked) has no
                // candidate count, and its prompt and thoughts still bill.
                optional_count(usage, "candidatesTokenCount")?,
                cached,
                0,
                optional_count(usage, "thoughtsTokenCount")?,
            ))
        }
    }?;
    let total_key = if protocol == WireProtocol::Gemini {
        "totalTokenCount"
    } else {
        "total_tokens"
    };
    if let Some(total) = usage.get(total_key) {
        let total = total.as_u64()?;
        // Some APIs/SDKs use zero for an absent total. Never replace explicit
        // dimensions with that sentinel, or invent a missing dimension from it.
        let disjoint_total = [
            tokens.input(),
            tokens.output(),
            tokens.cache_read(),
            tokens.cache_write(),
            tokens.reasoning(),
        ]
        .into_iter()
        .try_fold(0_u64, u64::checked_add)?;
        if total != 0 && total != disjoint_total {
            return None;
        }
    }
    Some(tokens)
}

/// Reads a `text/event-stream` answer one event at a time. Only an event's
/// structure is kept: the text of a JSON string past
/// [`MAX_KEPT_STRING_BYTES`] is dropped as it streams by, so a terminal event
/// that repeats a long answer (OpenAI's `response.completed`) still parses
/// for its usage within [`MAX_EVENT_BYTES`]. Usage, ids and stop reasons are
/// short; content is never read.
#[derive(Default)]
struct SseDecoder {
    /// The start of the current line, until it shows whether it is `data:`.
    field: Vec<u8>,
    line: SseLine,
    /// A `\r` in a data line, held until it shows whether it ends the line.
    carriage_return: bool,
    data: Vec<u8>,
    text: JsonText,
    oversized: bool,
}

/// What the current line of an event stream is, as far as it has come.
#[derive(Default, Clone, Copy)]
enum SseLine {
    /// Its start could still be `data:`, or a blank line that ends an event.
    #[default]
    Start,
    /// `data:` came; an optional space comes next.
    DataField,
    /// A data line's value, streaming into the event.
    Data,
    /// Another field or a comment, which nothing reads.
    Other,
}

const SSE_DATA_FIELD: &[u8] = b"data:";

impl SseDecoder {
    fn push(&mut self, bytes: &[u8], facts: &mut Facts) {
        if self.oversized || facts.terminal {
            return;
        }
        for &byte in bytes {
            if self.data.len() >= MAX_EVENT_BYTES {
                self.oversized = true;
                facts.invalid = true;
                self.data.clear();
                return;
            }
            if byte == b'\n' {
                self.end_line(facts);
                if facts.terminal {
                    return;
                }
                continue;
            }
            match self.line {
                SseLine::Start => {
                    self.field.push(byte);
                    if self.field == SSE_DATA_FIELD {
                        self.line = SseLine::DataField;
                    } else if self.field != b"\r" && !SSE_DATA_FIELD.starts_with(&self.field) {
                        self.line = SseLine::Other;
                    }
                }
                SseLine::DataField => {
                    self.line = SseLine::Data;
                    if byte != b' ' {
                        self.data_byte(byte);
                    }
                }
                SseLine::Data => self.data_byte(byte),
                SseLine::Other => {}
            }
        }
    }

    fn data_byte(&mut self, byte: u8) {
        if std::mem::take(&mut self.carriage_return) {
            self.keep(b'\r');
        }
        if byte == b'\r' {
            self.carriage_return = true;
        } else {
            self.keep(byte);
        }
    }

    fn keep(&mut self, byte: u8) {
        if self.text.keeps(byte) {
            self.data.push(byte);
        }
    }

    fn end_line(&mut self, facts: &mut Facts) {
        match self.line {
            SseLine::Start if self.field.is_empty() || self.field == b"\r" => {
                if self.data.last() == Some(&b'\n') {
                    self.data.pop();
                }
                if !self.data.is_empty() {
                    facts.event(&self.data);
                }
                self.data.clear();
                self.text = JsonText::default();
            }
            SseLine::DataField | SseLine::Data => self.data.push(b'\n'),
            SseLine::Start | SseLine::Other => {}
        }
        self.line = SseLine::Start;
        self.field.clear();
        self.carriage_return = false;
    }
}

/// How much of one JSON string an event keeps: enough for any id, status or
/// reason; content runs past it.
const MAX_KEPT_STRING_BYTES: usize = 1024;

/// Where an event's JSON text is, byte by byte, to drop long strings' text
/// and still leave valid JSON.
#[derive(Default)]
struct JsonText {
    string: Option<JsonString>,
}

#[derive(Default)]
struct JsonString {
    kept: usize,
    escaped: bool,
    /// Hex digits of a `\u` escape still to come, and its value so far.
    hex_left: u8,
    hex: u32,
    /// The last escape was a UTF-16 high surrogate, which its low half must
    /// follow.
    high_surrogate: bool,
    /// The rest of the string's text is dropped.
    dropping: bool,
}

impl JsonText {
    /// Whether `byte`, next in the event, is kept.
    fn keeps(&mut self, byte: u8) -> bool {
        let Some(string) = &mut self.string else {
            if byte == b'"' {
                self.string = Some(JsonString::default());
            }
            return true;
        };
        if string.dropping {
            if string.escaped {
                string.escaped = false;
            } else if byte == b'\\' {
                string.escaped = true;
            } else if byte == b'"' {
                self.string = None;
                return true;
            }
            return false;
        }
        if string.escaped {
            string.escaped = false;
            if byte == b'u' {
                string.hex_left = 4;
                string.hex = 0;
            }
        } else if string.hex_left > 0 {
            string.hex = (string.hex << 4) | char::from(byte).to_digit(16).unwrap_or(0);
            string.hex_left -= 1;
            if string.hex_left == 0 {
                string.high_surrogate = (0xD800..=0xDBFF).contains(&string.hex);
            }
        } else if byte == b'"' {
            self.string = None;
            return true;
        } else if string.kept >= MAX_KEPT_STRING_BYTES && byte.is_ascii() && !string.high_surrogate
        {
            // An ASCII byte outside an escape starts a character, so what
            // is kept ends whole.
            string.dropping = true;
            string.escaped = byte == b'\\';
            return false;
        } else if byte == b'\\' {
            string.escaped = true;
        } else {
            string.high_surrogate = false;
        }
        string.kept += 1;
        true
    }
}
