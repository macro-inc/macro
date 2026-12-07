//! The content domain: every request whose host is the content host or under
//! it comes here and nowhere else, and nothing else comes here.
//!
//! - `frame.<content host>/<document id>`: Macro's frame document.
//! - `frame.<content host>/__macro/frame/1.js`: its script.
//! - `<document id>.<content host>/__macro/runtime/<n>.js`: the runtime stub.
//! - `<document id>.<content host>/__macro/styles/<n>.css` and
//!   `/__macro/fonts/<name>`: the stylesheet a page may link, and its fonts.
//! - `<document id>.<content host>/__macro/components/<n>.js`: the components
//!   script a page may load.
//! - `<document id>.<content host>/t/<token>/<path>`: a version's files.
//!
//! The token is never recorded: spans carry the document, version, file path
//! and the token's keyed viewer hash.

#[cfg(test)]
mod test;

use std::sync::Arc;

use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use nom::bytes::complete::take_while1;
use nom::character::complete::{char, space0};
use nom::combinator::all_consuming;
use nom::multi::{many0, separated_list0};
use nom::sequence::{delimited, preceded, separated_pair};
use nom::{IResult, Parser};

use crate::domain::api::ArtifactsApi;
use crate::domain::assets;
use crate::domain::error::ArtifactError;
use crate::domain::models::RuntimeVersion;
use crate::domain::origins::{
    COMPONENTS_PATH_PREFIX, ContentHost, FONTS_PATH_PREFIX, RUNTIME_PATH_PREFIX, STYLES_PATH_PREFIX,
};
use crate::domain::policy::{self, Header};

/// The request's host, from the URI authority or the `Host` header.
pub fn request_host(request: &Request) -> Option<String> {
    request
        .uri()
        .authority()
        .map(|authority| authority.as_str().to_owned())
        .or_else(|| {
            request
                .headers()
                .get(header::HOST)
                .and_then(|host| host.to_str().ok())
                .map(str::to_owned)
        })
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

/// Macro's own file on the content domain. They change with a deploy, under
/// the same name, so caches keep them only briefly.
fn asset(content_type: &str, body: impl Into<Body>) -> Response {
    let mut response = response(
        StatusCode::OK,
        policy::asset_headers(),
        content_type,
        body.into(),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=300"),
    );
    response
}

fn script(body: &'static str) -> Response {
    asset("text/javascript; charset=utf-8", body)
}

/// The components script, gzipped for every client that takes gzip.
fn components(name: &str, headers: &HeaderMap) -> Response {
    let Some(script_file) = assets::components_script(name) else {
        return refused(StatusCode::NOT_FOUND);
    };
    let mut response = if accepts_gzip(headers) {
        let mut response = asset("text/javascript; charset=utf-8", script_file.gzip);
        response
            .headers_mut()
            .insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        response
    } else {
        script(script_file.source)
    };
    response
        .headers_mut()
        .insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    response
}

/// Whether `Accept-Encoding` takes gzip: named (`gzip`, `x-gzip`) or through
/// `*`, and not refused with `q=0`. A header that does not parse takes none.
fn accepts_gzip(headers: &HeaderMap) -> bool {
    let codings: Vec<Coding<'_>> = headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|value| accept_encoding(value).ok().map(|(_, codings)| codings))
        .flatten()
        .collect();
    let named = codings.iter().find(|coding| {
        coding.name.eq_ignore_ascii_case("gzip") || coding.name.eq_ignore_ascii_case("x-gzip")
    });
    let any = codings.iter().find(|coding| coding.name == "*");
    named.or(any).is_some_and(|coding| !coding.refused)
}

/// One content coding of `Accept-Encoding`.
struct Coding<'a> {
    name: &'a str,
    /// Its weight is `q=0`.
    refused: bool,
}

/// A token (RFC 9110 `tchar`s): a coding, a parameter's name or its value.
fn token(input: &str) -> IResult<&str, &str> {
    take_while1(|c: char| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c)).parse(input)
}

fn coding(input: &str) -> IResult<&str, Coding<'_>> {
    let parameter = preceded(
        (space0, char(';'), space0),
        separated_pair(token, char('='), token),
    );
    delimited(space0, (token, many0(parameter)), space0)
        .map(|(name, parameters)| Coding {
            name,
            refused: parameters.iter().any(|(key, value)| {
                key.eq_ignore_ascii_case("q")
                    && value.parse::<f32>().is_ok_and(|weight| weight == 0.0)
            }),
        })
        .parse(input)
}

fn accept_encoding(input: &str) -> IResult<&str, Vec<Coding<'_>>> {
    all_consuming(separated_list0(char(','), coding)).parse(input)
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
    if let Some(name) = path.strip_prefix(STYLES_PATH_PREFIX) {
        return match assets::stylesheet(name) {
            Some(sheet) => asset("text/css; charset=utf-8", sheet),
            None => refused(StatusCode::NOT_FOUND),
        };
    }
    if let Some(name) = path.strip_prefix(COMPONENTS_PATH_PREFIX) {
        return components(name, headers);
    }
    if let Some(name) = path.strip_prefix(FONTS_PATH_PREFIX) {
        return match assets::font(name) {
            Some(font) => asset("font/woff2", font),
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
    let Some(host) = request_host(&request) else {
        return refused(StatusCode::NOT_FOUND);
    };
    let path = request.uri().path();
    let headers = request.headers();

    match service.origins().classify(&host) {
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
