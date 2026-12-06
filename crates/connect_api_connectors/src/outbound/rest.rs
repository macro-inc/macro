//! What every API connector's REST client shares: building a path, reading
//! an answer, and one traced send per attempt.
//!
//! Each adapter's public method is a `connect.vendor.rest` span (`service`,
//! `method`, `attempts`, `outcome`); each attempt inside it is a
//! `connect.vendor.request` span (`vendor_status`, `error_kind`) whose trace
//! context goes to the vendor. Never the URL, path or query: they hold file
//! ids and search text.

use reqwest::{RequestBuilder, Response, StatusCode, header::HeaderMap};
use serde_json::Value;
use tracing::{Instrument as _, field::Empty};
use url::Url;

use crate::domain::models::{ApsError, RestError};
use connect_core::outbound::{
    vendor,
    vendor::{VendorFailure, retry_transient},
};

/// Segments go through the URL encoder, so a file id from a tool call can't
/// walk to another path. A base that can't take a path (no adapter is built
/// with one) is a final transport failure, not a panic.
pub(crate) fn with_path(
    base: &Url,
    root: &[&str],
    segments: &[&str],
    query: &[(&str, &str)],
    service: &'static str,
) -> Result<Url, RestError> {
    let mut url = base.clone();
    url.path_segments_mut()
        .map_err(|()| RestError::Transport {
            service,
            failure: VendorFailure::Final,
        })?
        .pop_if_empty()
        .extend(root)
        .extend(segments);
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    Ok(url)
}

/// Sends one attempt in its own `connect.vendor.request` span, with that
/// span's trace context in the request's headers.
pub(crate) async fn send(request: RequestBuilder) -> Result<Response, reqwest::Error> {
    let span = tracing::info_span!(
        "connect.vendor.request",
        vendor_status = Empty,
        error_kind = Empty
    );
    async move {
        let mut headers = HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let sent = request.headers(headers).send().await;
        let span = tracing::Span::current();
        match &sent {
            Ok(response) => span.record("vendor_status", response.status().as_u16()),
            Err(error) => span.record("error_kind", error_kind(error)),
        };
        sent
    }
    .instrument(span)
    .await
}

/// A transport failure as one fixed word: never the error's text, which
/// quotes the URL.
pub(crate) fn error_kind(error: &reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "timeout"
    } else if error.is_connect() {
        "connect"
    } else if error.is_body() || error.is_decode() {
        "body"
    } else {
        "request"
    }
}

/// A vendor's failure, as the transport saw it.
pub(crate) fn transport_error(service: &'static str, error: &reqwest::Error) -> RestError {
    RestError::Transport {
        service,
        failure: vendor::of_transport(error),
    }
}

/// APS's failure, as the transport saw it.
pub(crate) fn aps_transport_error(error: &reqwest::Error) -> ApsError {
    ApsError::Unreachable {
        transient: vendor::of_transport(error).is_transient(),
    }
}

/// How a vendor call ended, as one fixed word for its span.
pub(crate) trait Outcome {
    fn outcome(&self) -> &'static str;
}

impl Outcome for RestError {
    fn outcome(&self) -> &'static str {
        match self {
            Self::Unauthorized => "unauthorized",
            Self::Api { .. } => "refused",
            Self::Transport { .. } => "unreachable",
        }
    }
}

/// Records how many attempts a call took and how it ended on the current
/// (`connect.vendor.rest`) span, once, and hands the result back.
pub(crate) fn finished<T, E: Outcome>((result, attempts): (Result<T, E>, u32)) -> Result<T, E> {
    let span = tracing::Span::current();
    span.record("attempts", attempts);
    span.record(
        "outcome",
        match &result {
            Ok(_) => "ok",
            Err(error) => error.outcome(),
        },
    );
    result
}

/// A call sent once: one attempt.
pub(crate) fn once<T, E>(result: Result<T, E>) -> (Result<T, E>, u32) {
    (result, 1)
}

/// Whether a read is sent again. A rate limit isn't: Google's quota windows
/// outlast any retry here, so the caller hears it and tries again itself.
pub(crate) fn is_transient(error: &RestError) -> bool {
    error.failure().is_transient() && !matches!(error, RestError::Api { status: 429, .. })
}

/// [`json_body`] for a read, sent again while Google fails: a read is safe
/// to repeat. A write is sent once. Returns the attempts it took.
pub(crate) async fn json_read(
    request: impl Fn() -> Result<RequestBuilder, RestError>,
    service: &'static str,
) -> (Result<Value, RestError>, u32) {
    retry_transient(
        || async { json_body(request()?, service).await },
        is_transient,
    )
    .await
}

pub(crate) async fn json_body(
    request: RequestBuilder,
    service: &'static str,
) -> Result<Value, RestError> {
    let transport = |error: reqwest::Error| transport_error(service, &error);
    let response = send(request).await.map_err(transport)?;
    checked(response, service)
        .await?
        .json()
        .await
        .map_err(transport)
}

pub(crate) async fn checked(
    response: Response,
    service: &'static str,
) -> Result<Response, RestError> {
    if vendor::of_response(&response).is_none() {
        return Ok(response);
    }
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED {
        return Err(RestError::Unauthorized);
    }
    let body: Value = response.json().await.unwrap_or(Value::Null);
    let message = body["error"]["message"]
        .as_str()
        .unwrap_or("no message")
        .to_owned();
    Err(RestError::Api {
        service,
        status: status.as_u16(),
        message,
    })
}
