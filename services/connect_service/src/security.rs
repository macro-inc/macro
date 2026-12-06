//! The headers every response carries, and the check that keeps other sites
//! from submitting Connect's forms. One layer over the whole router, so a new
//! page gets them without asking. A handler that sets one of these headers
//! itself (the admin's CSP and referrer policy) keeps its own.

use axum::{
    extract::Request,
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

/// For a page that loads only what Connect serves itself: no inline script or
/// style, no frames, forms post back here.
pub const PAGE_CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; img-src 'self' data:; connect-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'";

/// An SVG opened on its own runs nothing; as an `<img>` it isn't affected.
const SVG_CSP: &str = "default-src 'none'; sandbox";

const HSTS: &str = "max-age=63072000; includeSubDomains";
const PERMISSIONS: &str = "camera=(), microphone=(), geolocation=(), usb=()";

/// Paths other sites embed: catalog JSON and app icons.
fn embeddable(path: &str) -> bool {
    path.starts_with("/v1/catalog")
}

/// Paths a customer's window may open as a popup and watch: the connect flow,
/// from Connect's link through the vendor and back. A cross-origin opener
/// policy here would cut the customer's handle on the window.
fn opened_by_customers(path: &str) -> bool {
    path.starts_with("/v1/connect/") || path.starts_with("/v1/oauth/") || path == "/connected"
}

/// Whether a request's own headers say it came from a page on another site.
/// Browsers send `Sec-Fetch-Site`; older ones only `Origin`, compared with the
/// host the request was sent to. Neither header (curl, an SDK) is not a
/// browser, so there's no victim session to ride.
fn cross_site(headers: &HeaderMap) -> bool {
    if let Some(site) = headers.get("sec-fetch-site") {
        return !matches!(site.as_bytes(), b"same-origin" | b"none");
    }
    let Some(origin) = headers.get(header::ORIGIN) else {
        return false;
    };
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok());
    let origin_host = origin
        .to_str()
        .ok()
        .and_then(|origin| url::Url::parse(origin).ok())
        .and_then(|url| {
            url.host_str().map(|host| match url.port() {
                Some(port) => format!("{host}:{port}"),
                None => host.to_owned(),
            })
        });
    match (origin_host, host) {
        (Some(origin), Some(host)) => !origin.eq_ignore_ascii_case(host),
        _ => true,
    }
}

/// An HTML form's submission, as opposed to an API call with a JSON body.
fn form_post(request: &Request) -> bool {
    request.method() == Method::POST
        && request
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| {
                let value = value.to_ascii_lowercase();
                value.starts_with("application/x-www-form-urlencoded")
                    || value.starts_with("multipart/form-data")
                    || value.starts_with("text/plain")
            })
}

fn set_default(headers: &mut HeaderMap, name: HeaderName, value: &'static str) {
    headers
        .entry(name)
        .or_insert(HeaderValue::from_static(value));
}

/// Refuses a form posted from another site, then adds the headers.
pub async fn layer(request: Request, next: Next) -> Response {
    if form_post(&request) && cross_site(request.headers()) {
        return (StatusCode::FORBIDDEN, "cross-site form submission refused").into_response();
    }
    let path = request.uri().path().to_owned();
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if content_type.starts_with("text/html") {
        set_default(headers, header::CONTENT_SECURITY_POLICY, PAGE_CSP);
    } else if content_type.starts_with("image/svg+xml") {
        set_default(headers, header::CONTENT_SECURITY_POLICY, SVG_CSP);
    }
    set_default(headers, header::STRICT_TRANSPORT_SECURITY, HSTS);
    set_default(headers, header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    set_default(headers, header::X_FRAME_OPTIONS, "DENY");
    set_default(
        headers,
        header::REFERRER_POLICY,
        "strict-origin-when-cross-origin",
    );
    set_default(
        headers,
        HeaderName::from_static("permissions-policy"),
        PERMISSIONS,
    );
    set_default(
        headers,
        HeaderName::from_static("cross-origin-resource-policy"),
        if embeddable(&path) {
            "cross-origin"
        } else {
            "same-origin"
        },
    );
    if !opened_by_customers(&path) {
        set_default(
            headers,
            HeaderName::from_static("cross-origin-opener-policy"),
            "same-origin",
        );
    }
    // Pages show keys and account data; nothing is cached unless its handler
    // says so (the versioned stylesheet and scripts).
    set_default(headers, header::CACHE_CONTROL, "no-store");
    response
}

#[cfg(test)]
mod test;
