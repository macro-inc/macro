//! `/brain/openai/v1/responses` and
//! `/brain/google/v1beta/models/{model}:{method}` on the harness's egress
//! listener.

use std::sync::Arc;
use std::time::Duration;

use ai_usage_core::financial::RunId;
use axum::{
    Json, Router,
    body::{Body, to_bytes},
    extract::{Path, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{any, post},
};
use axum_extra::headers::{Authorization, HeaderMapExt, authorization::Bearer};
use tracing::{Instrument, Span, field::Empty};

use brain_gateway_core::models::Provider;
use brain_gateway_core::ports::{BrainCallers, ProviderWire, ScreenNotices};
use brain_gateway_core::rejection::{REFUSAL_HEADER, Rejection, RejectionKind};
use brain_gateway_core::request::Target;
use brain_gateway_core::service::{BrainAnswer, BrainGateway, BrainRequest};

#[cfg(test)]
mod test;

/// The header a teammate's brain marks its main loop's requests with; only
/// those take screen notices.
pub const MAIN_LOOP_HEADER: &str = "x-macro-agent-loop";
/// The header carrying the brain's id for the wake or turn, kept as the
/// usage journal's run.
pub const INVOCATION_HEADER: &str = "x-macro-invocation";
const MAIN_LOOP: &str = "main";
/// What a call whose wake header names no wake is told.
const BAD_WAKE: &str =
    "x-macro-agent-session-id names no wake: send a UUIDv7 from the last day, or no header";
/// What a call whose invocation header is not a run id is told.
const BAD_INVOCATION: &str = "x-macro-invocation is not a non-nil UUID: send one, or no header";
/// The largest request body taken.
const MAX_REQUEST_BYTES: usize = 32 * 1024 * 1024;

/// The span of one brain call; the fields the domain records are its own.
macro_rules! brain_span {
    ($name:literal, $provider:expr) => {
        tracing::info_span!(
            $name,
            gen_ai.operation.name = "chat",
            gen_ai.provider.name = $provider.name(),
            agent.user.id = Empty,
            agent.team.id = Empty,
            gen_ai.request.model = Empty,
            gen_ai.response.id = Empty,
            gen_ai.response.finish_reasons = Empty,
            gen_ai.usage.input_tokens = Empty,
            gen_ai.usage.output_tokens = Empty,
            gen_ai.usage.cache_read.input_tokens = Empty,
            gen_ai.usage.cache_creation.input_tokens = Empty,
            brain.invocation = Empty,
            agent.wake.id = Empty,
            brain.stream = Empty,
            brain.notices = Empty,
            brain.outcome = Empty,
            brain.usage = Empty,
            brain.pricing_id = Empty,
            brain.caller = Empty,
            brain.broke = Empty,
            http.response.status_code = Empty,
            otel.status_code = Empty,
        )
    };
}

/// The OpenAI routes, merged into the egress gateway router.
pub fn openai_router<Wire, Callers, Notices>(
    gateway: BrainGateway<Wire, Callers, Notices>,
) -> Router
where
    Wire: ProviderWire,
    Callers: BrainCallers,
    Notices: ScreenNotices,
{
    Router::new()
        .route(
            "/brain/openai/v1/responses",
            post(responses::<Wire, Callers, Notices>),
        )
        .route("/brain/openai/{*rest}", any(unsupported_openai))
        .with_state(Arc::new(gateway))
        // Adopts the caller's traceparent, so the call's span joins the
        // brain's trace.
        .layer(
            macro_tower_layers::MacroRequestIdAndTracingLayer::new(Duration::from_millis(200))
                .into_inner(),
        )
}

/// The Gemini routes, merged into the egress gateway router.
pub fn google_router<Wire, Callers, Notices>(
    gateway: BrainGateway<Wire, Callers, Notices>,
) -> Router
where
    Wire: ProviderWire,
    Callers: BrainCallers,
    Notices: ScreenNotices,
{
    Router::new()
        .route(
            "/brain/google/v1beta/models/{call}",
            post(generate_content::<Wire, Callers, Notices>),
        )
        .route("/brain/google/{*rest}", any(unsupported_google))
        .with_state(Arc::new(gateway))
        .layer(
            macro_tower_layers::MacroRequestIdAndTracingLayer::new(Duration::from_millis(200))
                .into_inner(),
        )
}

async fn unsupported_google() -> Response {
    refusal(
        Provider::Google,
        Rejection::new(
            RejectionKind::UnsupportedEndpoint,
            "Macro's Gemini gateway serves only POST /v1beta/models/{model}:generateContent and :streamGenerateContent",
        ),
    )
}

async fn generate_content<Wire, Callers, Notices>(
    State(gateway): State<Arc<BrainGateway<Wire, Callers, Notices>>>,
    Path(call): Path<String>,
    request: Request,
) -> Response
where
    Wire: ProviderWire,
    Callers: BrainCallers,
    Notices: ScreenNotices,
{
    let span = brain_span!("brain.google.generate_content", Provider::Google);
    let query = request.uri().query().map(str::to_owned);
    serve(&gateway, Target::Google { call, query }, request, span).await
}

async fn unsupported_openai() -> Response {
    refusal(
        Provider::Openai,
        Rejection::new(
            RejectionKind::UnsupportedEndpoint,
            "Macro's OpenAI gateway serves only POST /v1/responses",
        ),
    )
}

async fn responses<Wire, Callers, Notices>(
    State(gateway): State<Arc<BrainGateway<Wire, Callers, Notices>>>,
    request: Request,
) -> Response
where
    Wire: ProviderWire,
    Callers: BrainCallers,
    Notices: ScreenNotices,
{
    let span = brain_span!("brain.openai.responses", Provider::Openai);
    serve(&gateway, Target::OpenaiResponses, request, span).await
}

async fn serve<Wire, Callers, Notices>(
    gateway: &BrainGateway<Wire, Callers, Notices>,
    target: Target,
    request: Request,
    span: Span,
) -> Response
where
    Wire: ProviderWire,
    Callers: BrainCallers,
    Notices: ScreenNotices,
{
    let provider = target.provider();
    let answer = async {
        let (parts, body) = request.into_parts();
        let body = to_bytes(body, MAX_REQUEST_BYTES)
            .await
            .map_err(|_| Rejection::invalid("request body is unreadable or too large"))?;
        let wake = agent_wake::WakeId::from_header(
            parts
                .headers
                .get(agent_wake::WAKE_HEADER)
                .map(HeaderValue::as_bytes),
            chrono::Utc::now(),
        )
        .map_err(|_| Rejection::invalid(BAD_WAKE))?;
        if let Some(wake) = wake {
            span.record("agent.wake.id", tracing::field::display(wake));
        }
        let invocation =
            invocation(&parts.headers).map_err(|()| Rejection::invalid(BAD_INVOCATION))?;
        if let Some(invocation) = invocation {
            span.record(
                "brain.invocation",
                tracing::field::display(invocation.as_uuid()),
            );
        }
        let request = BrainRequest {
            target,
            key: parts
                .headers
                .typed_get::<Authorization<Bearer>>()
                .map(|bearer| bearer.token().to_owned()),
            main_loop: main_loop(&parts.headers),
            invocation,
            wake,
            body,
        };
        gateway.call(request, &span).await
    }
    .instrument(span.clone())
    .await;
    match answer {
        Ok(answer) => passed_on(answer),
        Err(rejection) => {
            span.record("brain.outcome", rejection.kind.outcome());
            span.record(
                "http.response.status_code",
                i64::from(rejection.kind.status()),
            );
            if rejection.kind.status() >= 500 {
                span.record("otel.status_code", "ERROR");
            }
            refusal(provider, rejection)
        }
    }
}

fn main_loop(headers: &HeaderMap) -> bool {
    headers
        .get(MAIN_LOOP_HEADER)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case(MAIN_LOOP))
}

/// The run an `x-macro-invocation` header names: none without the header, an
/// error for one that is not a run id, so a malformed id never splits a
/// brain's usage across fresh runs.
fn invocation(headers: &HeaderMap) -> Result<Option<RunId>, ()> {
    let Some(value) = headers.get(INVOCATION_HEADER) else {
        return Ok(None);
    };
    let id = value
        .to_str()
        .ok()
        .and_then(|value| uuid::Uuid::parse_str(value.trim()).ok())
        .ok_or(())?;
    RunId::try_from(id).map(Some).map_err(|_| ())
}

fn passed_on(answer: BrainAnswer) -> Response {
    let mut response = Response::new(Body::from_stream(answer.body));
    *response.status_mut() = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::BAD_GATEWAY);
    let headers = response.headers_mut();
    let mut put = |name: header::HeaderName, value: Option<String>| {
        if let Some(value) = value.and_then(|value| HeaderValue::from_str(&value).ok()) {
            headers.insert(name, value);
        }
    };
    put(header::CONTENT_TYPE, answer.content_type);
    put(header::RETRY_AFTER, answer.retry_after);
    put(
        header::HeaderName::from_static("x-request-id"),
        answer.request_id,
    );
    response
}

/// A refusal in the provider's own error shape, so its clients surface it.
fn refusal(provider: Provider, rejection: Rejection) -> Response {
    let status =
        StatusCode::from_u16(rejection.kind.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let body = match provider {
        Provider::Openai => serde_json::json!({
            "error": {
                "type": openai_error_type(rejection.kind),
                "code": rejection.kind.outcome(),
                "message": rejection.message,
            },
        }),
        Provider::Google => serde_json::json!({
            "error": {
                "code": rejection.kind.status(),
                "message": rejection.message,
                "status": google_status(rejection.kind),
            },
        }),
    };
    let mut response = (status, Json(body)).into_response();
    if let Some(retry_after) = rejection.retry_after {
        response.headers_mut().insert(
            header::RETRY_AFTER,
            HeaderValue::from(retry_after.as_secs()),
        );
    }
    if let Some(code) = rejection.kind.refusal_code() {
        response.headers_mut().insert(
            header::HeaderName::from_static(REFUSAL_HEADER),
            HeaderValue::from_static(code.as_str()),
        );
    }
    response
}

fn openai_error_type(kind: RejectionKind) -> &'static str {
    match kind {
        RejectionKind::Unauthenticated => "authentication_error",
        RejectionKind::Forbidden | RejectionKind::OutOfAiCredits => "permission_error",
        RejectionKind::InvalidRequest | RejectionKind::ModelNotAllowed => "invalid_request_error",
        RejectionKind::UnsupportedEndpoint => "not_found_error",
        RejectionKind::AgentHeld
        | RejectionKind::Unavailable
        | RejectionKind::UpstreamUnreachable => "service_unavailable",
        RejectionKind::ProviderRefused(_) => "api_error",
    }
}

/// Google's canonical status for a refusal.
fn google_status(kind: RejectionKind) -> &'static str {
    match kind {
        RejectionKind::Unauthenticated => "UNAUTHENTICATED",
        RejectionKind::Forbidden | RejectionKind::OutOfAiCredits => "PERMISSION_DENIED",
        RejectionKind::InvalidRequest | RejectionKind::ModelNotAllowed => "INVALID_ARGUMENT",
        RejectionKind::UnsupportedEndpoint => "NOT_FOUND",
        RejectionKind::AgentHeld
        | RejectionKind::Unavailable
        | RejectionKind::UpstreamUnreachable => "UNAVAILABLE",
        RejectionKind::ProviderRefused(status) => match status {
            400 => "INVALID_ARGUMENT",
            401 => "UNAUTHENTICATED",
            403 => "PERMISSION_DENIED",
            404 => "NOT_FOUND",
            429 => "RESOURCE_EXHAUSTED",
            503 => "UNAVAILABLE",
            _ if status >= 500 => "INTERNAL",
            _ => "FAILED_PRECONDITION",
        },
    }
}
