//! The content domain: every request whose host is the content host or under
//! it comes here and nowhere else, and nothing else comes here. The host is
//! the `Host` header's; a request whose URI authority names another host,
//! when either is a content host, is refused, never routed by either.
//!
//! - `frame.<content host>/<document id>`: Macro's frame document.
//! - `frame.<content host>/__macro/frame/1.js`: its script.
//! - `<document id>.<content host>/__macro/runtime/<n>.js`: the runtime stub.
//! - `<document id>.<content host>/t/<token>/<path>`: a version's files.
//!
//! The token is never recorded: spans carry the document, version, file path
//! and the token's keyed viewer hash.

#[cfg(test)]
mod test;

use std::sync::Arc;

use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Version, header};
use axum::response::{IntoResponse, Response};
use chrono::Utc;

use artifacts_core::api::ArtifactsApi;
use artifacts_core::assets;
use artifacts_core::error::ArtifactError;
use artifacts_core::models::RuntimeVersion;
use artifacts_core::origins::{ContentHost, ContentOrigins, RUNTIME_PATH_PREFIX};
use artifacts_core::policy::{self, Header};

/// Why a request names no one host, so it is refused rather than routed by
/// either of the hosts it carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmbiguousHost {
    /// Its URI authority (an absolute-form request line, or HTTP/2's
    /// `:authority`) names another host than its `Host` header, and one of
    /// the two is a content host.
    Conflicting,
    /// It carries more than one `Host` header.
    SeveralHostHeaders,
    /// Its `Host` header is not readable text.
    UnreadableHostHeader,
    /// It is HTTP/1 with a URI authority and no `Host` header.
    MissingHostHeader,
}

impl IntoResponse for AmbiguousHost {
    fn into_response(self) -> Response {
        refused(StatusCode::BAD_REQUEST)
    }
}

/// The request's host, as its `Host` header names it: the load balancer and
/// the edge route and filter on that header, so DSS must decide on the same
/// value. A URI authority never picks the host: one that names another host
/// than `Host` is [`AmbiguousHost::Conflicting`] when either is a content
/// host of `origins`, so a content host never reaches the API and the API
/// host never serves content. Only HTTP/2 and later, which carry the host as
/// `:authority` and need no `Host` header, fall back to it.
pub fn request_host<'r>(
    origins: &ContentOrigins,
    request: &'r Request,
) -> Result<Option<&'r str>, AmbiguousHost> {
    let mut hosts = request.headers().get_all(header::HOST).iter();
    let host = match (hosts.next(), hosts.next()) {
        (None, _) => None,
        (Some(host), None) => Some(
            host.to_str()
                .map_err(|_| AmbiguousHost::UnreadableHostHeader)?,
        ),
        (Some(_), Some(_)) => return Err(AmbiguousHost::SeveralHostHeaders),
    };
    let authority = request
        .uri()
        .authority()
        .map(|authority| authority.as_str());
    match (host, authority) {
        (Some(host), Some(authority))
            if !host.eq_ignore_ascii_case(authority)
                && (origins.owns(host) || origins.owns(authority)) =>
        {
            Err(AmbiguousHost::Conflicting)
        }
        (Some(host), _) => Ok(Some(host)),
        (None, Some(authority)) if request.version() >= Version::HTTP_2 => Ok(Some(authority)),
        (None, Some(_)) => Err(AmbiguousHost::MissingHostHeader),
        (None, None) => Ok(None),
    }
}

/// Serve `request` here when its host is the content host or under it,
/// refuse it when it names no one host, and hand anything else to `next`
/// (the API). A content host never reaches `next`, whatever the URI says.
pub async fn serve_or<T, F, Fut>(service: Arc<T>, request: Request, next: F) -> Response
where
    T: ArtifactsApi,
    F: FnOnce(Request) -> Fut,
    Fut: Future<Output = Response>,
{
    match request_host(service.origins(), &request) {
        Ok(Some(host)) if service.origins().owns(host) => serve(service, request).await,
        Ok(_) => next(request).await,
        Err(ambiguous) => {
            refused_ambiguous(&request, ambiguous);
            ambiguous.into_response()
        }
    }
}

/// Log a refused [`AmbiguousHost`] with what tells it apart, never the hosts
/// themselves.
fn refused_ambiguous(request: &Request, reason: AmbiguousHost) {
    tracing::warn!(
        reason = ?reason,
        http.version = ?request.version(),
        has_authority = request.uri().authority().is_some(),
        host_headers = request.headers().get_all(header::HOST).iter().count(),
        "refused a request that names no one host"
    );
}

fn response(status: StatusCode, headers: Vec<Header>, content_type: &str, body: Body) -> Response {
    let mut response = Response::new(body);
    *response.status_mut() = status;
    let map = response.headers_mut();
    for (name, value) in headers {
        if let Ok(value) = HeaderValue::from_str(&value) {
            map.insert(name, value);
        }
    }
    if let Ok(value) = HeaderValue::from_str(content_type) {
        map.insert(header::CONTENT_TYPE, value);
    }
    response
}

fn refused(status: StatusCode) -> Response {
    let mut response = status.into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// A document request that is not for a frame: the frame document and pages
/// are only ever framed, so a top-level visit is refused before it can pose
/// as anything at this address.
fn is_top_level(headers: &HeaderMap) -> bool {
    headers
        .get("sec-fetch-dest")
        .is_some_and(|dest| dest.as_bytes() == b"document")
}

fn script(body: &'static str) -> Response {
    let mut response = response(
        StatusCode::OK,
        policy::asset_headers(),
        "text/javascript; charset=utf-8",
        Body::from(body),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=300"),
    );
    response
}

fn serve_frame<T: ArtifactsApi>(service: &T, path: &str, headers: &HeaderMap) -> Response {
    if path == assets::FRAME_SCRIPT_PATH {
        return script(assets::FRAME_SCRIPT);
    }

    let document_id = path.trim_start_matches('/');
    let is_document_id = uuid::Uuid::parse_str(document_id)
        .is_ok_and(|id| id.hyphenated().to_string() == document_id);
    if !is_document_id {
        return refused(StatusCode::NOT_FOUND);
    }
    if is_top_level(headers) {
        return refused(StatusCode::FORBIDDEN);
    }

    let mut response = response(
        StatusCode::OK,
        policy::frame_headers(service.origins(), document_id),
        "text/html; charset=utf-8",
        Body::from(assets::FRAME_HTML),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
}

async fn serve_artifact<T: ArtifactsApi>(
    service: &T,
    document_id: &str,
    path: &str,
    headers: &HeaderMap,
) -> Response {
    if let Some(name) = path.strip_prefix(RUNTIME_PATH_PREFIX) {
        return match name.strip_suffix(".js").and_then(RuntimeVersion::parse) {
            Some(runtime) => script(assets::runtime_script(runtime)),
            None => refused(StatusCode::NOT_FOUND),
        };
    }

    let Some((token, file_path)) = path
        .strip_prefix("/t/")
        .map(|rest| rest.split_once('/').unwrap_or((rest, "")))
    else {
        return refused(StatusCode::NOT_FOUND);
    };

    let served = match service
        .content(document_id, token, file_path, Utc::now())
        .await
    {
        Ok(served) => served,
        Err(ArtifactError::InvalidToken) => return refused(StatusCode::UNAUTHORIZED),
        Err(
            ArtifactError::NotFound
            | ArtifactError::VersionNotFound(_)
            | ArtifactError::SceneNotFound(_),
        ) => return refused(StatusCode::NOT_FOUND),
        Err(error) => {
            tracing::error!(error = ?error, "serving artifact content failed");
            return refused(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    if served.content_type.starts_with("text/html") && is_top_level(headers) {
        return refused(StatusCode::FORBIDDEN);
    }

    let etag = format!("\"{}\"", served.etag);
    let not_modified = headers
        .get(header::IF_NONE_MATCH)
        .is_some_and(|value| value.as_bytes() == etag.as_bytes());

    let (status, body) = if not_modified {
        (StatusCode::NOT_MODIFIED, Body::empty())
    } else {
        (StatusCode::OK, Body::from(served.bytes))
    };
    let mut response = response(
        status,
        policy::page_headers(service.origins()),
        &served.content_type,
        body,
    );
    let map = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(&etag) {
        map.insert(header::ETAG, value);
    }
    // A token URL always names the same version's same bytes.
    map.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=31536000, immutable"),
    );
    response
}

/// Serve one request for the content domain.
pub async fn serve<T: ArtifactsApi>(service: Arc<T>, request: Request) -> Response {
    let span = tracing::info_span!(
        "artifact.content_request",
        host_kind = tracing::field::Empty,
        http.response.status_code = tracing::field::Empty,
    );
    let response = tracing::Instrument::instrument(
        route(service.as_ref(), request, span.clone()),
        span.clone(),
    )
    .await;
    span.record("http.response.status_code", response.status().as_u16());
    response
}

async fn route<T: ArtifactsApi>(service: &T, request: Request, span: tracing::Span) -> Response {
    if request.method() != Method::GET && request.method() != Method::HEAD {
        return refused(StatusCode::METHOD_NOT_ALLOWED);
    }
    let host = match request_host(service.origins(), &request) {
        Ok(Some(host)) => host,
        Ok(None) => return refused(StatusCode::NOT_FOUND),
        Err(ambiguous) => {
            refused_ambiguous(&request, ambiguous);
            return ambiguous.into_response();
        }
    };
    let path = request.uri().path();
    let headers = request.headers();

    match service.origins().classify(host) {
        Some(ContentHost::Frame) => {
            span.record("host_kind", "frame");
            serve_frame(service, path, headers)
        }
        Some(ContentHost::Artifact(document_id)) => {
            span.record("host_kind", "artifact");
            serve_artifact(service, &document_id, path, headers).await
        }
        None => refused(StatusCode::NOT_FOUND),
    }
}
