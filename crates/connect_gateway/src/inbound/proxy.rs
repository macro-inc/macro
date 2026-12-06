use std::time::Instant;

use axum::{
    Json,
    body::Body,
    extract::{Extension, Path, Request, State},
    http::{HeaderMap, Method, StatusCode, header, header::HeaderName},
    response::{IntoResponse, Response},
};
use bytes::Bytes;
use connect_client::wire::McpErrorResponse;
use connect_registry::{Connector, Status};
use futures::StreamExt as _;
use uuid::Uuid;

use connect_core::domain::Error;

use super::GatewayState;

mod headers;

/// The largest request body the gateway keeps to send again after a refresh.
pub const RETRY_BODY_LIMIT: usize = 1024 * 1024;

/// The newest protocol version that still opens with `initialize`.
const LATEST_WITH_INITIALIZE: &str = "2025-11-25";
/// The first version without it: there the lifecycle is `server/discover`
/// and per-request metadata.
const FIRST_WITHOUT_INITIALIZE: &str = "2026-07-28";
const PROTOCOL_VERSION: HeaderName = HeaderName::from_static("mcp-protocol-version");

/// An `initialize` that asks for a version without the handshake, asked for
/// [`LATEST_WITH_INITIALIZE`] instead. `None` for every other body. The only
/// change the gateway makes to what a client says: everything else, body and
/// headers, passes as sent but for [`headers`]' deny lists.
///
/// rmcp 3.9's default client sends exactly this, and a vendor that knows
/// 2026-07-28 refuses it instead of negotiating down (dev, 2026-11-12: Google
/// "Method not supported", Datadog "unsupported protocol version", Zendesk
/// 400 on the header, GitHub ends the session). The spec's answer to a
/// version a server can't open with is the newest one it can, so the gateway
/// asks the vendor for that; the vendor's answer tells the client where the
/// session is.
fn negotiable_initialize(body: &[u8]) -> Option<Bytes> {
    let mut value = serde_json::from_slice::<serde_json::Value>(body).ok()?;
    if value.get("method")?.as_str()? != "initialize" {
        return None;
    }
    let version = value.get_mut("params")?.get_mut("protocolVersion")?;
    // Versions are dates, so they order as text.
    if version.as_str()? < FIRST_WITHOUT_INITIALIZE {
        return None;
    }
    *version = LATEST_WITH_INITIALIZE.into();
    serde_json::to_vec(&value).ok().map(Bytes::from)
}

pub fn error(status: StatusCode, code: &'static str, app_id: &str) -> Response {
    (
        status,
        Json(McpErrorResponse {
            error: code.to_owned(),
            app_id: app_id.to_owned(),
        }),
    )
        .into_response()
}

pub fn domain_error(error_value: Error, app_id: &str) -> Response {
    match error_value {
        Error::NotFound => error(StatusCode::NOT_FOUND, "not_found", app_id),
        Error::NeedsReauth => error(StatusCode::CONFLICT, "needs_reauth", app_id),
        // The vendor couldn't refresh the token: theirs, as token export says.
        Error::OAuth => error(StatusCode::BAD_GATEWAY, "oauth_failed", app_id),
        _ => error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", app_id),
    }
}

async fn request_body(body: Body) -> Result<(reqwest::Body, Option<Bytes>), axum::Error> {
    let mut stream = body.into_data_stream();
    let mut prefix = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        if prefix.len() + chunk.len() > RETRY_BODY_LIMIT {
            let body = async_stream::stream! {
                yield Ok::<Bytes, axum::Error>(Bytes::from(prefix));
                yield Ok(chunk);
                while let Some(next) = stream.next().await {
                    yield next;
                }
            };
            return Ok((reqwest::Body::wrap_stream(body), None));
        }
        prefix.extend_from_slice(&chunk);
    }
    let bytes = Bytes::from(prefix);
    Ok((reqwest::Body::from(bytes.clone()), Some(bytes)))
}

#[utoipa::path(
    tag = "mcp",
    method(post, get, delete),
    path = "/v1/users/{external_user_id}/mcp/{app_id}",
    params(("external_user_id" = String, Path), ("app_id" = String, Path)),
    responses(
        (status = 200, description = "MCP response; JSON or SSE"),
        (status = 401, description = "Invalid customer key"),
        (status = 404, body = McpErrorResponse),
        (status = 409, body = McpErrorResponse, description = "Connection needs reauthorization"),
        (status = 502, body = McpErrorResponse, description = "The vendor failed: vendor_error, or oauth_failed when it couldn't refresh the token")
    ),
    security(("customer_key" = []))
)]
#[tracing::instrument(
    name = "connect.mcp.proxy",
    skip_all,
    fields(customer_id = %customer_id, app_id = %connect_core::domain::models::log_app_id(&app_id), method, vendor_status, refresh_retry, bytes, time_to_first_byte_ms)
)]
pub async fn proxy(
    State(state): State<GatewayState>,
    Extension(customer_id): Extension<Uuid>,
    Path((user_id, app_id)): Path<(String, String)>,
    request: Request,
) -> Response {
    if state.apps.iter().any(|app| {
        app.id.as_str() == app_id && app.status == Status::Live && app.connector == Connector::Api
    }) {
        return state
            .api_connectors
            .serve(customer_id, &user_id, &app_id, request)
            .await;
    }
    let mcp_url = match state.grants.mcp_url(customer_id, &user_id, &app_id).await {
        Ok(url) => url,
        Err(error_value) => return domain_error(error_value, &app_id),
    };
    let span = tracing::Span::current();
    let (parts, body) = request.into_parts();
    let (mut outbound_body, mut replay) = match request_body(body).await {
        Ok(body) => body,
        Err(_) => return error(StatusCode::BAD_REQUEST, "invalid_body", &app_id),
    };
    let mut parts = parts;
    if parts.method == Method::POST
        && let Some(bytes) = replay.as_deref().and_then(negotiable_initialize)
    {
        if parts.headers.contains_key(&PROTOCOL_VERSION) {
            parts.headers.insert(
                PROTOCOL_VERSION,
                header::HeaderValue::from_static(LATEST_WITH_INITIALIZE),
            );
        }
        outbound_body = reqwest::Body::from(bytes.clone());
        replay = Some(bytes);
    }
    // The tool a `tools/call` names, for the connect funnel's first tool call.
    let mut tool_call = None;
    if parts.method == Method::POST
        && let Some(bytes) = &replay
        && let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes)
        && let Some(method) = value.get("method").and_then(serde_json::Value::as_str)
    {
        span.record("method", method);
        if method == "tools/call" {
            tool_call = Some(
                value["params"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            );
        }
    }
    let grant = match state.grants.mcp_grant(customer_id, &user_id, &app_id).await {
        Ok(grant) => grant,
        Err(error_value) => return domain_error(error_value, &app_id),
    };
    let mut token = grant;
    let mut retried = false;
    let mut outbound_body = Some(outbound_body);
    loop {
        let mut headers = HeaderMap::new();
        headers::forward_request(&parts.headers, &mut headers);
        let Some(body) = outbound_body.take() else {
            return error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", &app_id);
        };
        let started = Instant::now();
        let response = state
            .mcp_http
            .send(
                parts.method.clone(),
                &mcp_url,
                headers,
                &token.access_token,
                body,
            )
            .await;
        let response = match response {
            Ok(response) => response,
            Err(_) => {
                span.record("refresh_retry", "vendor_error");
                return error(StatusCode::BAD_GATEWAY, "vendor_error", &app_id);
            }
        };
        span.record("vendor_status", response.status().as_u16());
        // Ending a session is not worth a token: a vendor that refuses DELETE
        // with 401 (Coda does) would otherwise cost a refresh, and a 502, for
        // every session a client closes. Its answer goes back as it is.
        let ending_session = parts.method == Method::DELETE;
        if response.status() == StatusCode::UNAUTHORIZED && !ending_session {
            match state
                .grants
                .recover_vendor_unauthorized(
                    customer_id,
                    &user_id,
                    &app_id,
                    &token.access_token,
                    replay.is_some(),
                    retried,
                )
                .await
            {
                Ok(Some(grant)) => {
                    retried = true;
                    token = grant;
                    if let Some(bytes) = &replay {
                        outbound_body = Some(reqwest::Body::from(bytes.clone()));
                    }
                    continue;
                }
                Ok(None) => {}
                Err(error_value) => {
                    span.record(
                        "refresh_retry",
                        if retried {
                            "second_401"
                        } else {
                            "refresh_failed"
                        },
                    );
                    return domain_error(error_value, &app_id);
                }
            }
        }
        span.record(
            "refresh_retry",
            if retried {
                "success"
            } else if ending_session {
                "none"
            } else if response.status() == StatusCode::UNAUTHORIZED {
                "body_too_large"
            } else {
                "none"
            },
        );
        if let Some(tool) = &tool_call {
            state
                .grants
                .record_tool_call(
                    customer_id,
                    &user_id,
                    &app_id,
                    tool,
                    response.status().is_success(),
                )
                .await;
        }
        return stream_response(response, span, started, &app_id);
    }
}

fn stream_response(
    response: reqwest::Response,
    span: tracing::Span,
    started: Instant,
    app_id: &str,
) -> Response {
    let mut builder = Response::builder().status(response.status());
    if let Some(destination) = builder.headers_mut() {
        headers::forward_response(response.headers(), destination);
    }
    let mut source = response.bytes_stream();
    let response_body = async_stream::stream! {
        let mut total = 0_u64;
        let mut first = true;
        while let Some(next) = source.next().await {
            match next {
                Ok(bytes) => {
                    if first {
                        span.record("time_to_first_byte_ms", started.elapsed().as_millis() as u64);
                        first = false;
                    }
                    total += bytes.len() as u64;
                    span.record("bytes", total);
                    yield Ok::<Bytes, reqwest::Error>(bytes);
                }
                Err(error_value) => {
                    tracing::warn!(parent: &span, error = ?error_value, "MCP response stream failed");
                    yield Err(error_value);
                    break;
                }
            }
        }
        if first {
            span.record("time_to_first_byte_ms", started.elapsed().as_millis() as u64);
            span.record("bytes", 0_u64);
        }
    };
    builder
        .body(Body::from_stream(response_body))
        .unwrap_or_else(|_| error(StatusCode::BAD_GATEWAY, "vendor_error", app_id))
}
#[cfg(test)]
mod test;
