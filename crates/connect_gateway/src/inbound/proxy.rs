//! The gateway's handler: the HTTP mechanics around [`GatewayService::proxy`].

use std::{sync::Arc, time::Instant};

use axum::{
    Json,
    body::Body,
    extract::{Extension, Path, Request, State},
    http::{HeaderMap, Method, StatusCode, header, header::HeaderName},
    response::{IntoResponse, Response},
};
use bytes::Bytes;
use connect_client::wire::McpErrorResponse;
use futures::StreamExt as _;
use uuid::Uuid;

use connect_core::domain::Error;

use super::ApiConnectors;
use crate::{
    domain::{
        ForwardBody, GatewayService, McpMethod, McpRequest, ProxyError, RETRY_BODY_LIMIT, Route,
        negotiation::{LATEST_WITH_INITIALIZE, negotiable_initialize},
    },
    outbound::{ForwardedRequest, VendorAnswer, VendorMcp},
};

mod headers;

const PROTOCOL_VERSION: HeaderName = HeaderName::from_static("mcp-protocol-version");

/// The handler's state: the gateway's service, and Connect's own servers.
#[derive(Clone)]
pub(super) struct ProxyState {
    pub(super) gateway: Arc<GatewayService<VendorMcp>>,
    pub(super) api_connectors: Arc<dyn ApiConnectors>,
}

/// The gateway's own error answer: `{error, app_id}` with `status`.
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

/// A connections error as the gateway answers it: 404 `not_found`, 409
/// `needs_reauth`, 502 `oauth_failed`, else 500 `internal_error`.
pub fn domain_error(error_value: Error, app_id: &str) -> Response {
    match error_value {
        Error::NotFound => error(StatusCode::NOT_FOUND, "not_found", app_id),
        Error::NeedsReauth => error(StatusCode::CONFLICT, "needs_reauth", app_id),
        // The vendor couldn't refresh the token: theirs, as token export says.
        Error::OAuth => error(StatusCode::BAD_GATEWAY, "oauth_failed", app_id),
        _ => error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", app_id),
    }
}

/// The body as the policy takes it: whole up to [`RETRY_BODY_LIMIT`], else
/// what was read so far and the rest as one stream.
async fn request_body(body: Body) -> Result<ForwardBody<reqwest::Body>, axum::Error> {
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
            return Ok(ForwardBody::Streaming(reqwest::Body::wrap_stream(body)));
        }
        prefix.extend_from_slice(&chunk);
    }
    Ok(ForwardBody::Replayable(Bytes::from(prefix)))
}

/// The route takes POST, GET and DELETE; axum routes HEAD with GET, and it
/// goes to the vendor as HEAD, like a GET to the policy.
fn mcp_method(method: &Method) -> McpMethod {
    match *method {
        Method::POST => McpMethod::Post,
        Method::DELETE => McpMethod::Delete,
        _ => McpMethod::Get,
    }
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
    fields(customer_id = %customer_id, app_id = %connect_core::domain::models::log_app_id(&app_id), route, method, vendor_status, refresh_retry, bytes, time_to_first_byte_ms)
)]
pub async fn proxy(
    State(state): State<ProxyState>,
    Extension(customer_id): Extension<Uuid>,
    Path((user_id, app_id)): Path<(String, String)>,
    request: Request,
) -> Response {
    let span = tracing::Span::current();
    let route = state.gateway.route(&app_id);
    span.record("route", <&str>::from(route));
    if route == Route::ApiConnector {
        return state
            .api_connectors
            .serve(customer_id, &user_id, &app_id, request)
            .await;
    }
    let mcp_url = match state.gateway.mcp_url(customer_id, &user_id, &app_id).await {
        Ok(url) => url,
        Err(error_value) => return domain_error(error_value, &app_id),
    };
    let (mut parts, body) = request.into_parts();
    let method = mcp_method(&parts.method);
    let mut body = match request_body(body).await {
        Ok(body) => body,
        Err(_) => return error(StatusCode::BAD_REQUEST, "invalid_body", &app_id),
    };
    if method == McpMethod::Post
        && let ForwardBody::Replayable(bytes) = &body
        && let Some(negotiated) = negotiable_initialize(bytes)
    {
        if parts.headers.contains_key(&PROTOCOL_VERSION) {
            parts.headers.insert(
                PROTOCOL_VERSION,
                header::HeaderValue::from_static(LATEST_WITH_INITIALIZE),
            );
        }
        body = ForwardBody::Replayable(negotiated);
    }
    let mut headers = HeaderMap::new();
    headers::forward_request(&parts.headers, &mut headers);
    let request = McpRequest {
        method,
        forwarded: ForwardedRequest {
            method: parts.method,
            headers,
        },
        body,
    };
    match state
        .gateway
        .proxy(customer_id, &user_id, &app_id, &mcp_url, request)
        .await
    {
        Ok(VendorAnswer { response, sent_at }) => stream_response(response, span, sent_at, &app_id),
        Err(ProxyError::Domain(error_value)) => domain_error(error_value, &app_id),
        Err(ProxyError::VendorUnreachable) => {
            error(StatusCode::BAD_GATEWAY, "vendor_error", &app_id)
        }
        Err(ProxyError::NothingToReplay) => {
            error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", &app_id)
        }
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
                    tracing::warn!(
                        parent: &span,
                        error_kind = crate::outbound::error_kind(&error_value),
                        "MCP response stream failed"
                    );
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
