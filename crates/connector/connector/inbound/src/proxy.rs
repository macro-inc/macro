//! `ANY /connections/{id}/proxy/{path…}`: the provider request as-is in, the
//! provider response as-is out, its body streamed.

use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum_extra::headers::{Connection, HeaderMapExt};
use bytes::Bytes;
use connector_core::model::{ConnectionId, ERROR_HEADER, Error};
use http::{HeaderMap, HeaderName, StatusCode, Uri, header};
use http_body_util::{BodyExt, LengthLimitError, Limited};
use serde::Deserialize;
use tracing::field::Empty;

use crate::EdgeState;
use crate::error::{error_response, error_response_with_status, traced};
use crate::private::VerifiedCaller;

#[cfg(test)]
mod test;

/// The route prefix the proxy is nested under. Nesting strips it, so the
/// handler sees the provider path exactly as the caller encoded it.
pub(crate) const PREFIX: &str = "/connections/{id}/proxy";

/// As in Nango: names a base URL (scheme and host, maybe a path) to send the
/// path under instead of the provider's. The core accepts it only for a host
/// in the provider's `allowed_hosts`.
pub const BASE_URL_OVERRIDE: &str = "base-url-override";

/// Hop-by-hop headers (RFC 9110 §7.6.1): they describe one connection, never
/// the end-to-end message, so they are dropped both ways.
const HOP_BY_HOP: [HeaderName; 9] = [
    header::CONNECTION,
    HeaderName::from_static("keep-alive"),
    HeaderName::from_static("proxy-connection"),
    header::PROXY_AUTHENTICATE,
    header::PROXY_AUTHORIZATION,
    header::TE,
    header::TRAILER,
    header::TRANSFER_ENCODING,
    header::UPGRADE,
];

/// Request headers that belong to the hop from Macro, never to the provider:
/// the caller's Macro token, the override itself, the edge's own host, the
/// request id the edge assigns, and Macro's trace context.
const CALLER_ONLY: [HeaderName; 7] = [
    header::AUTHORIZATION,
    HeaderName::from_static(BASE_URL_OVERRIDE),
    header::HOST,
    HeaderName::from_static("x-request-id"),
    HeaderName::from_static("traceparent"),
    HeaderName::from_static("tracestate"),
    HeaderName::from_static("baggage"),
];

/// The connection the proxy route names.
#[derive(Deserialize)]
pub(crate) struct ProxyPath {
    id: String,
}

/// Sends the caller's request to the provider through `Proxy::call` and
/// returns the provider's response with its body streaming through.
pub(crate) async fn call(
    State(state): State<EdgeState>,
    VerifiedCaller(caller): VerifiedCaller,
    Path(ProxyPath { id }): Path<ProxyPath>,
    request: Request,
) -> Response {
    let (parts, body) = request.into_parts();
    let override_base = parts.headers.get(BASE_URL_OVERRIDE).cloned();
    let span = tracing::info_span!(
        "connector.proxy",
        connector.connection_id = %id,
        http.request.method = %parts.method,
        connector.override_host = Empty,
        connector.request_bytes = Empty,
        connector.outcome = Empty,
    );

    let uri = match target_uri(&parts.uri, override_base.as_ref()) {
        Ok(uri) => uri,
        Err(error) => return error_response(&error),
    };
    if let Some(host) = uri.host() {
        span.record("connector.override_host", host);
    }

    let body = match read_body(&parts.headers, body, state.max_request_bytes).await {
        Ok(body) => body,
        Err(response) => return *response,
    };
    span.record("connector.request_bytes", body.len());

    let mut outgoing = http::Request::new(body);
    *outgoing.method_mut() = parts.method;
    *outgoing.uri_mut() = uri;
    *outgoing.headers_mut() = forwarded_headers(parts.headers);

    let id = ConnectionId(id);
    match traced(span, state.proxy.call_as(&caller, &id, outgoing)).await {
        Ok(response) => {
            let (mut head, body) = response.into_parts();
            strip_hop_by_hop(&mut head.headers);
            // A provider can't pose as the service.
            head.headers.remove(ERROR_HEADER);
            Response::from_parts(head, Body::new(body))
        }
        Err(error) => error_response(&error),
    }
}

/// `ANY /connections/{id}/proxy/`, which the nest doesn't route: the root,
/// as `/connections/{id}/proxy` is.
pub(crate) async fn call_root(
    state: State<EdgeState>,
    caller: VerifiedCaller,
    path: Path<ProxyPath>,
    mut request: Request,
) -> Response {
    let root = match request.uri().query() {
        Some(query) => format!("/?{query}"),
        None => "/".to_owned(),
    };
    match root.parse() {
        Ok(uri) => *request.uri_mut() = uri,
        Err(_) => return error_response(&Error::Invalid("bad proxy query".into())),
    }
    call(state, caller, path, request).await
}

/// The URI `Proxy::call` takes: the caller's path and query exactly as sent
/// (the nest stripped the route prefix), under `Base-Url-Override` when given.
fn target_uri(
    request: &Uri,
    override_base: Option<&http::HeaderValue>,
) -> connector_core::model::Result<Uri> {
    let path_and_query = match request.path_and_query() {
        Some(path_and_query) => path_and_query.as_str(),
        None => "/",
    };
    let Some(base) = override_base else {
        return path_and_query
            .parse()
            .map_err(|_| Error::Invalid("bad proxy path".into()));
    };

    let invalid = || Error::Invalid("Base-Url-Override must be an absolute URL".into());
    let base = base.to_str().map_err(|_| invalid())?;
    let parsed: Uri = base.parse().map_err(|_| invalid())?;
    if parsed.scheme().is_none() || parsed.authority().is_none() {
        return Err(invalid());
    }
    format!("{}{path_and_query}", base.trim_end_matches('/'))
        .parse()
        .map_err(|_| invalid())
}

/// The whole request body, refused with 413 over `max` bytes. Held whole
/// because the core resends the same bytes on a retry.
async fn read_body(headers: &HeaderMap, body: Body, max: usize) -> Result<Bytes, Box<Response>> {
    let too_large = || {
        Box::new(error_response_with_status(
            StatusCode::PAYLOAD_TOO_LARGE,
            &Error::Invalid(format!("request body over {max} bytes")),
        ))
    };

    let declared = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok()?.parse::<usize>().ok());
    if declared.is_some_and(|length| length > max) {
        return Err(too_large());
    }

    match Limited::new(body, max).collect().await {
        Ok(collected) => Ok(collected.to_bytes()),
        Err(error) if error.downcast_ref::<LengthLimitError>().is_some() => Err(too_large()),
        Err(_) => Err(Box::new(error_response(&Error::Invalid(
            "the request body could not be read".into(),
        )))),
    }
}

/// The caller's headers minus the hop-by-hop ones and those that belong to
/// the hop from Macro (its token above all).
fn forwarded_headers(mut headers: HeaderMap) -> HeaderMap {
    strip_hop_by_hop(&mut headers);
    for name in &CALLER_ONLY {
        headers.remove(name);
    }
    headers
}

/// Drops the hop-by-hop headers, and any header the `Connection` header names.
fn strip_hop_by_hop(headers: &mut HeaderMap) {
    if let Some(connection) = headers.typed_get::<Connection>() {
        let named: Vec<HeaderName> = headers
            .keys()
            .filter(|name| connection.contains(*name))
            .cloned()
            .collect();
        for name in named {
            headers.remove(name);
        }
    }
    for name in &HOP_BY_HOP {
        headers.remove(name);
    }
}
