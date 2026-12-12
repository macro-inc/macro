mod resolver;

use crate::api::context::AuthorizationService;

use axum::Router;
use axum::body::Body;
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use bytes::Bytes;
use futures::StreamExt;
use futures::stream::BoxStream;
use macro_middleware::tracking::ClientIp;
use reqwest::StatusCode;
use serde::Deserialize;
use shared_types::response::ErrorResponse;
use std::error::Error;
use std::fmt;
use std::net::IpAddr;
use std::sync::Arc;
use url::Url;
use utoipa::ToSchema;
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

use resolver::PrivateIpFilteringResolver;

/// 10 MB max image size
const MAX_IMAGE_SIZE: u64 = 10 * 1024 * 1024;

/// Leading bytes read to infer an image type the upstream didn't name; enough
/// for every signature in [`sniff_raster`], AVIF's compatible brands included.
const SNIFF_LEN: usize = 64;

/// Maximum number of redirects to follow per proxied fetch. Matches the
/// previous reqwest-managed `Policy::limited(5)` behaviour.
const MAX_REDIRECTS: u8 = 5;

/// Default request timeout for a proxied fetch.
const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

/// Default connect timeout for a proxied fetch.
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// User-Agent for the primary upstream fetch. `reqwest` sends none by default,
/// and some origins (strict WAFs, bare nginx) 403 requests with no User-Agent;
/// a browser-like string clears those rules. Shaped like Gmail's image proxy —
/// a real browser string plus a proxy identifier. A minority of hosts do the
/// reverse, so [`proxy_request_handler`] retries once with no UA on failure.
const UPSTREAM_USER_AGENT: &str = "Mozilla/5.0 (compatible; MacroImageProxy/1.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

/// Build the HTTP client used to fetch upstream images.
///
/// SSRF mitigations baked into the client:
///
/// 1. **Redirects disabled** at the reqwest level so the manual loop in
///    [`proxy_request_handler`] can run [`assert_not_internal`] on every hop
///    and follows up to [`MAX_REDIRECTS`] redirects itself.
/// 2. **Private-IP-filtering DNS resolver** ([`PrivateIpFilteringResolver`])
///    enforces the same private-IP check at the moment reqwest actually
///    connects, closing the DNS-rebinding TOCTOU window where the preflight
///    and the connect attempt could see different answers from the
///    authoritative DNS server.
///
/// Owning the client construction here keeps the mitigation inseparable from
/// the handler that relies on it — callers can't accidentally hand in a
/// redirect-following or unfiltered client.
pub(crate) fn build_http_client() -> anyhow::Result<reqwest::Client> {
    let client = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .dns_resolver(Arc::new(PrivateIpFilteringResolver))
        .build()?;
    Ok(client)
}

#[derive(Debug)]
pub enum ProxyError {
    InvalidUrl(String),
    InvalidScheme,
    MissingHost,
    DnsLookupFailed(std::io::Error),
    PrivateIp,
    UpstreamTimeout(String),
    UpstreamConnect(String),
    UpstreamRedirect(String),
    UpstreamNetwork(String),
    UpstreamStatus(reqwest::StatusCode),
    UnsupportedMediaType(String),
    ImageTooLarge { content_length: u64 },
    ResponseBuild(axum::http::Error),
}

impl ProxyError {
    /// Whether this failure might be the upstream rejecting our User-Agent —
    /// a non-2xx status or a non-image challenge page. Worth one retry with no
    /// UA. Network/timeout/redirect errors aren't UA-related, so we don't retry
    /// those (it would just double latency on genuinely-broken hosts).
    fn is_retryable_without_ua(&self) -> bool {
        matches!(
            self,
            Self::UpstreamStatus(_) | Self::UnsupportedMediaType(_)
        )
    }
}

impl ProxyError {
    /// The span's `outcome`: what refused the image, to filter traces by.
    fn outcome(&self) -> &'static str {
        match self {
            Self::InvalidUrl(_) | Self::InvalidScheme | Self::MissingHost => "invalid_url",
            Self::DnsLookupFailed(_) => "dns_lookup_failed",
            Self::PrivateIp => "private_ip",
            Self::UpstreamTimeout(_) => "upstream_timeout",
            Self::UpstreamConnect(_) => "upstream_connect",
            Self::UpstreamRedirect(_) => "upstream_redirect",
            Self::UpstreamNetwork(_) => "upstream_network",
            Self::UpstreamStatus(status) if status.is_client_error() => "upstream_client_error",
            Self::UpstreamStatus(_) => "upstream_server_error",
            Self::UnsupportedMediaType(_) => "unsupported_media_type",
            Self::ImageTooLarge { .. } => "image_too_large",
            Self::ResponseBuild(_) => "response_build_failed",
        }
    }
}

impl fmt::Display for ProxyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUrl(e) => write!(f, "invalid URL: {e}"),
            Self::InvalidScheme => write!(f, "only http/https URLs are allowed"),
            Self::MissingHost => write!(f, "missing host"),
            Self::DnsLookupFailed(e) => write!(f, "DNS lookup failed: {e}"),
            Self::PrivateIp => write!(f, "requests to private/internal IPs are not allowed"),
            Self::UpstreamTimeout(chain) => {
                write!(f, "timeout fetching upstream image: {chain}")
            }
            Self::UpstreamConnect(chain) => {
                write!(f, "connection error fetching upstream image: {chain}")
            }
            Self::UpstreamRedirect(chain) => {
                write!(f, "too many redirects fetching upstream image: {chain}")
            }
            Self::UpstreamNetwork(chain) => {
                write!(f, "network error fetching upstream image: {chain}")
            }
            Self::UpstreamStatus(status) => write!(f, "upstream returned status {status}"),
            Self::UnsupportedMediaType(ct) => {
                write!(f, "upstream content-type is not a supported image: {ct}")
            }
            Self::ImageTooLarge { content_length } => write!(
                f,
                "image exceeds max size of {MAX_IMAGE_SIZE} bytes (Content-Length: {content_length})"
            ),
            Self::ResponseBuild(e) => write!(f, "could not build response: {e}"),
        }
    }
}

impl IntoResponse for ProxyError {
    fn into_response(self) -> Response {
        let status = match &self {
            Self::InvalidUrl(_)
            | Self::InvalidScheme
            | Self::MissingHost
            | Self::DnsLookupFailed(_) => StatusCode::BAD_REQUEST,
            Self::PrivateIp => StatusCode::FORBIDDEN,
            Self::UpstreamTimeout(_) => StatusCode::GATEWAY_TIMEOUT,
            // Hosts refuse hotlinking or have dropped the image; neither is
            // a gateway failure.
            Self::UpstreamStatus(status) if status.is_client_error() => StatusCode::NOT_FOUND,
            Self::UpstreamConnect(_)
            | Self::UpstreamRedirect(_)
            | Self::UpstreamNetwork(_)
            | Self::UpstreamStatus(_) => StatusCode::BAD_GATEWAY,
            Self::UnsupportedMediaType(_) => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::ImageTooLarge { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            Self::ResponseBuild(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        // A refusal the URL or its host settles (gone, not an image, too
        // large) stands for a while, so the browser keeps it rather than
        // asking again each time the image is shown: without this, a page
        // that re-renders a dead image asked for it every few seconds.
        // Timeouts and upstream 5xx may pass, so they are not kept.
        let mut response = (status, self.to_string()).into_response();
        if status.is_client_error() {
            response.headers_mut().insert(
                axum::http::header::CACHE_CONTROL,
                axum::http::HeaderValue::from_static(REFUSAL_CACHE_CONTROL),
            );
        }
        response
    }
}

/// How long a browser keeps a refusal the URL or its host settles.
pub(crate) const REFUSAL_CACHE_CONTROL: &str = "private, max-age=600";

#[derive(Debug, ToSchema, Deserialize)]
pub struct ProxyParams {
    pub url: String,
}

#[utoipa::path(
    get,
    path = "/proxy",
    params(("url" = String, Query, description = "The image url to proxy")),
    responses(
        (status = 401, description = "Unauthorized", body = ErrorResponse),
    ),
)]
// Every refusal here is the URL's or its host's doing, so it is a WARN log
// and the span's `outcome`, not an error status: a client re-requesting a
// dead image must not read as the service failing. The events below name
// their cause `reason`, because an `error` field marks the span failed. A
// response that fails to build is ours, and logs at ERROR where it happens.
// The URL is recorded (`params`), the caller is not: its id is an email.
#[tracing::instrument(
    skip(_user, http_client),
    fields(
        inferred_media_type = tracing::field::Empty,
        outcome = tracing::field::Empty,
    )
)]
pub async fn proxy_request_handler(
    _user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Query(params): Query<ProxyParams>,
    State(http_client): State<reqwest::Client>,
    _ip: ClientIp,
) -> Result<Response, ProxyError> {
    let result = proxy_image(&http_client, &params).await;
    let span = tracing::Span::current();
    match &result {
        Ok(_) => {
            span.record("outcome", "ok");
        }
        Err(refusal) => {
            span.record("outcome", refusal.outcome());
            tracing::warn!(outcome = refusal.outcome(), reason = %refusal, "image refused");
        }
    }
    result
}

async fn proxy_image(
    http_client: &reqwest::Client,
    params: &ProxyParams,
) -> Result<Response, ProxyError> {
    let url = validate_url(&params.url)?;

    // Primary attempt with a browser-like User-Agent — most hosts are fine
    // either way, but strict origins 403 a missing UA.
    let image = match fetch_image(http_client, url.clone(), true, &params.url).await {
        Ok(ok) => ok,
        // A minority of hosts reject our browser UA or serve a non-image
        // challenge page. Retry once with no UA to cover them.
        Err(err) if err.is_retryable_without_ua() => {
            tracing::info!(url = %params.url, reason = %err, "retrying upstream fetch without User-Agent");
            fetch_image(http_client, url, false, &params.url).await?
        }
        Err(err) => return Err(err),
    };

    if image.sniffed {
        tracing::Span::current().record("inferred_media_type", image.content_type.as_str());
    }

    let size_limited_stream = apply_size_limit(image.body, params.url.clone());

    image_response(&image.content_type, Body::from_stream(size_limited_stream))
}

/// An upstream image ready to stream, with the type it is served as.
struct UpstreamImage {
    content_type: String,
    /// The upstream's type was missing or generic, so the type came from the
    /// leading bytes: a raster type, or [`OCTET_STREAM`] when they show none.
    sniffed: bool,
    body: BoxStream<'static, Result<Bytes, reqwest::Error>>,
}

/// Fetch `url` and settle the type to serve it as: the upstream's when it
/// names an allowed image type; for a missing or generic one, the raster type
/// its leading bytes show, else [`OCTET_STREAM`].
async fn fetch_image(
    http_client: &reqwest::Client,
    url: Url,
    send_user_agent: bool,
    original_url: &str,
) -> Result<UpstreamImage, ProxyError> {
    let (response, content_type) = fetch_upstream(http_client, url, send_user_agent).await?;

    check_content_length(&response, original_url)?;

    let body = response.bytes_stream().boxed();
    if !is_generic_media_type(&content_type) {
        return Ok(UpstreamImage {
            content_type,
            sniffed: false,
            body,
        });
    }

    let (prefix, body) = read_prefix(body).await?;
    Ok(UpstreamImage {
        content_type: sniff_raster(&prefix).unwrap_or(OCTET_STREAM).to_owned(),
        sniffed: true,
        body,
    })
}

/// The first [`SNIFF_LEN`] bytes of `body` (all of it when shorter), and a
/// stream that still yields the whole body.
async fn read_prefix(
    body: BoxStream<'static, Result<Bytes, reqwest::Error>>,
) -> Result<(Vec<u8>, BoxStream<'static, Result<Bytes, reqwest::Error>>), ProxyError> {
    // Fused so a body that ended here is never polled again.
    let mut body = body.fuse();
    let mut prefix = Vec::with_capacity(SNIFF_LEN);
    let mut read = Vec::new();
    while prefix.len() < SNIFF_LEN {
        let Some(chunk) = body.next().await else {
            break;
        };
        let chunk = chunk.map_err(|e| {
            let error_chain = build_error_chain(&e);
            if e.is_timeout() {
                ProxyError::UpstreamTimeout(error_chain)
            } else {
                ProxyError::UpstreamNetwork(error_chain)
            }
        })?;
        let wanted = (SNIFF_LEN - prefix.len()).min(chunk.len());
        prefix.extend_from_slice(&chunk[..wanted]);
        read.push(Ok(chunk));
    }
    Ok((prefix, futures::stream::iter(read).chain(body).boxed()))
}

/// The raster image type `bytes` start with: PNG, JPEG, GIF, WebP, ICO or
/// AVIF. Never SVG or HTML: those are text that can run script once this
/// origin serves them under a type of our choosing.
fn sniff_raster(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some("image/x-icon");
    }
    if is_avif(bytes) {
        return Some("image/avif");
    }
    None
}

/// An ISO BMFF `ftyp` box naming an AVIF brand, as its major brand or among
/// its compatible brands. HEIC shares the box but not the brands.
fn is_avif(bytes: &[u8]) -> bool {
    if bytes.len() < 12 || &bytes[4..8] != b"ftyp" {
        return false;
    }
    let box_len = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let compatible = bytes.get(16..box_len.min(bytes.len())).unwrap_or_default();
    std::iter::once(&bytes[8..12])
        .chain(compatible.chunks_exact(4))
        .any(|brand| brand == b"avif" || brand == b"avis")
}

/// Wrap an upstream image body for re-serving from this origin. SVG is also
/// sent as an attachment, so a client that ignores the CSP sandbox from
/// [`sandbox_headers`] downloads it instead of rendering it. `<img>` ignores
/// `Content-Disposition`.
fn image_response(content_type: &str, body: Body) -> Result<Response, ProxyError> {
    let mut builder = Response::builder()
        .header("Content-Type", content_type)
        .header("Cache-Control", "public, max-age=31536000, immutable")
        .header("Cross-Origin-Resource-Policy", "cross-origin");
    if media_type(content_type) == SVG_MEDIA_TYPE {
        builder = builder.header("Content-Disposition", "attachment");
    }
    builder.body(body).map_err(|e| {
        tracing::error!(error=?e, "could not stream chunks");
        ProxyError::ResponseBuild(e)
    })
}

/// Content-Security-Policy on every proxy response. `sandbox` without
/// `allow-scripts` stops script in a document opened from this origin (an SVG
/// opened in a tab); inline styles stay allowed so SVGs render as documents.
const SANDBOX_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; sandbox";

/// Applied to every proxy response, errors and redirects included, so no
/// response from this origin is sniffed or runs script.
async fn sandbox_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(
        axum::http::header::X_CONTENT_TYPE_OPTIONS,
        axum::http::HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        axum::http::header::CONTENT_SECURITY_POLICY,
        axum::http::HeaderValue::from_static(SANDBOX_CSP),
    );
    response
}

/// Follow redirects (re-checking each hop for private IPs) and check the final
/// response names an allowed image type or a generic one, whose bytes
/// [`fetch_image`] sniffs. `send_user_agent` toggles the browser-like
/// [`UPSTREAM_USER_AGENT`] so the handler can fall back to a no-UA request.
async fn fetch_upstream(
    http_client: &reqwest::Client,
    mut url: Url,
    send_user_agent: bool,
) -> Result<(reqwest::Response, String), ProxyError> {
    let mut redirects_remaining = MAX_REDIRECTS;

    let response = loop {
        assert_not_internal(&url).await?;
        let response = send_request(http_client, &url, send_user_agent).await?;
        let status = response.status();

        if status.is_redirection() {
            if redirects_remaining == 0 {
                return Err(ProxyError::UpstreamRedirect(format!(
                    "exceeded maximum of {MAX_REDIRECTS} redirects"
                )));
            }
            let next = redirect_target(&url, &response)?;
            tracing::debug!(from = %url, to = %next, "following redirect");
            redirects_remaining -= 1;
            url = next;
            continue;
        }

        if !status.is_success() {
            tracing::warn!(url = %url, status = %status, with_user_agent = send_user_agent, "upstream returned non-success status");
            return Err(ProxyError::UpstreamStatus(status));
        }

        break response;
    };

    let content_type = extract_content_type(&response)?;

    Ok((response, content_type))
}

fn validate_url(raw_url: &str) -> Result<Url, ProxyError> {
    let mut url = Url::parse(raw_url).map_err(|e| ProxyError::InvalidUrl(e.to_string()))?;

    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(ProxyError::InvalidScheme);
    }

    url.set_fragment(None);
    Ok(url)
}

async fn assert_not_internal(url: &Url) -> Result<(), ProxyError> {
    let host = url.host_str().ok_or(ProxyError::MissingHost)?;

    let port = url.port_or_known_default().unwrap_or(80);
    let addrs = tokio::net::lookup_host(format!("{host}:{port}"))
        .await
        .map_err(ProxyError::DnsLookupFailed)?;

    for addr in addrs {
        if is_private_ip(&addr.ip()) {
            tracing::warn!(host, ip = %addr.ip(), "blocked request to private/internal IP");
            return Err(ProxyError::PrivateIp);
        }
    }

    Ok(())
}

fn is_private_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
        }
        IpAddr::V6(v6) => {
            if let Some(mapped_v4) = v6.to_ipv4_mapped() {
                return is_private_ip(&IpAddr::V4(mapped_v4));
            }
            v6.is_loopback()
                || v6.is_unspecified()
                // fc00::/7 — Unique Local Addresses (IPv6 equivalent of RFC1918).
                || v6.is_unique_local()
                // fe80::/10 — Link-local; reachable on the local segment only.
                || v6.is_unicast_link_local()
        }
    }
}

/// Issue a GET against `url`. The response is returned without inspecting its
/// status — the caller decides how to handle 3xx (redirect-follow) vs 4xx /
/// 5xx (error). This is intentional: the redirect loop in
/// [`proxy_request_handler`] needs to see 3xx responses so it can run
/// [`assert_not_internal`] against each hop before following.
async fn send_request(
    http_client: &reqwest::Client,
    url: &Url,
    send_user_agent: bool,
) -> Result<reqwest::Response, ProxyError> {
    let mut request = http_client.get(url.as_str());
    if send_user_agent {
        request = request.header(reqwest::header::USER_AGENT, UPSTREAM_USER_AGENT);
    }
    request.send().await.map_err(|e| {
        let error_chain = build_error_chain(&e);
        tracing::warn!(url = %url, reason = %error_chain, "upstream request failed");
        if e.is_timeout() {
            ProxyError::UpstreamTimeout(error_chain)
        } else if e.is_connect() {
            ProxyError::UpstreamConnect(error_chain)
        } else if e.is_redirect() {
            ProxyError::UpstreamRedirect(error_chain)
        } else {
            ProxyError::UpstreamNetwork(error_chain)
        }
    })
}

/// Resolve the `Location` header of a 3xx response into the next URL to
/// fetch, applying the same scheme / fragment hygiene as [`validate_url`].
///
/// Does **not** check the target's IPs — the caller must run
/// [`assert_not_internal`] on the returned URL before issuing the next
/// request, so a 302 → internal-IP cannot bypass the preflight.
fn redirect_target(current: &Url, response: &reqwest::Response) -> Result<Url, ProxyError> {
    let location = response
        .headers()
        .get(reqwest::header::LOCATION)
        .ok_or_else(|| {
            ProxyError::UpstreamRedirect("redirect response missing Location header".into())
        })?
        .to_str()
        .map_err(|e| ProxyError::UpstreamRedirect(format!("invalid Location header: {e}")))?;

    let mut next = current.join(location).map_err(|e| {
        ProxyError::UpstreamRedirect(format!("could not parse redirect target {location}: {e}"))
    })?;

    if next.scheme() != "http" && next.scheme() != "https" {
        return Err(ProxyError::InvalidScheme);
    }
    next.set_fragment(None);

    Ok(next)
}

fn extract_content_type(response: &reqwest::Response) -> Result<String, ProxyError> {
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();

    if !is_generic_media_type(&content_type) && !is_allowed_content_type(&content_type) {
        return Err(ProxyError::UnsupportedMediaType(content_type));
    }

    Ok(content_type)
}

const SVG_MEDIA_TYPE: &str = "image/svg+xml";

/// Upstream types that say nothing about the bytes. Many image hosts send one
/// (or an empty or missing Content-Type), so [`fetch_image`] serves the raster
/// type the body starts with instead, or [`OCTET_STREAM`] when it shows none.
const GENERIC_MEDIA_TYPES: &[&str] = &["", "application/octet-stream", "binary/octet-stream"];

/// The type for a generic body that is no known raster. With `nosniff` a
/// browser never renders it as a document, though `<img>` may still decode
/// formats such as BMP or HEIC from it.
const OCTET_STREAM: &str = "application/octet-stream";

/// Image types this proxy serves as the upstream names them; a generic type is
/// served as what [`fetch_image`] sniffs instead. SVG is safe here only because
/// of [`sandbox_headers`] and the attachment disposition in [`image_response`].
const ALLOWED_MEDIA_TYPES: &[&str] = &[
    "image/png",
    "image/x-png",
    "image/jpeg",
    "image/jpg",
    "image/pjpeg",
    "image/apng",
    "image/gif",
    "image/webp",
    "image/avif",
    "image/bmp",
    "image/x-ms-bmp",
    "image/tiff",
    "image/heic",
    "image/heif",
    "image/jxl",
    "image/x-icon",
    "image/vnd.microsoft.icon",
    SVG_MEDIA_TYPE,
];

/// The lowercased media type of a Content-Type, without parameters.
fn media_type(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or(content_type)
        .trim()
        .to_ascii_lowercase()
}

fn is_allowed_content_type(content_type: &str) -> bool {
    ALLOWED_MEDIA_TYPES.contains(&media_type(content_type).as_str())
}

fn is_generic_media_type(content_type: &str) -> bool {
    GENERIC_MEDIA_TYPES.contains(&media_type(content_type).as_str())
}

fn check_content_length(
    response: &reqwest::Response,
    original_url: &str,
) -> Result<(), ProxyError> {
    if let Some(content_length) = response.content_length() {
        tracing::info!(
            content_length,
            url = original_url,
            "upstream content length"
        );
        if content_length > MAX_IMAGE_SIZE {
            return Err(ProxyError::ImageTooLarge { content_length });
        }
    }
    Ok(())
}

fn apply_size_limit<S: futures::Stream<Item = Result<bytes::Bytes, reqwest::Error>> + Send>(
    stream: S,
    url: String,
) -> impl futures::Stream<Item = Result<bytes::Bytes, axum::Error>> + Send + use<S> {
    let mut bytes_received: u64 = 0;

    stream.map(move |chunk_result: Result<bytes::Bytes, reqwest::Error>| {
        let chunk = chunk_result.map_err(axum::Error::new)?;
        bytes_received += chunk.len() as u64;
        if bytes_received > MAX_IMAGE_SIZE {
            tracing::warn!(
                bytes_received,
                max = MAX_IMAGE_SIZE,
                url = url,
                "image exceeded max size during streaming"
            );
            return Err(axum::Error::new(std::io::Error::other(format!(
                "image exceeded max size of {MAX_IMAGE_SIZE} bytes during streaming"
            ))));
        }
        Ok(chunk)
    })
}

fn build_error_chain(err: &reqwest::Error) -> String {
    let mut chain = format!("{err}");
    let mut source = err.source();
    while let Some(cause) = source {
        chain.push_str(&format!("\nCaused by: {cause}"));
        source = cause.source();
    }
    chain
}

pub fn router() -> Router<crate::api::context::ApiContext> {
    with_sandbox_headers(Router::new().route("/", get(proxy_request_handler)))
}

fn with_sandbox_headers<State: Clone + Send + Sync + 'static>(
    router: Router<State>,
) -> Router<State> {
    // The fallback keeps unmatched paths under /proxy inside the layer.
    router
        .fallback(|| async { StatusCode::NOT_FOUND })
        .layer(axum::middleware::map_response(sandbox_headers))
}

#[cfg(test)]
mod test;
