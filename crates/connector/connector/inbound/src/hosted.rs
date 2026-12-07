//! The public surface: the hosted connect page, the OAuth callback and the
//! Client ID Metadata Document.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use askama::Template;
use axum::Form;
use axum::extract::rejection::{FormRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use connector_core::model::{Error, Field, Input, Screen, Secret, SessionId, Step};
use http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use sha2::{Digest, Sha256};
use tracing::field::Empty;
use url::Url;

use crate::EdgeState;
use crate::error::{add_error_headers, error_response, status, traced};

#[cfg(test)]
mod test;

/// The hosted pages' only style, inlined and allowed by its hash.
const PAGE_CSS: &str = include_str!("../templates/page.css");

/// The hosted pages' Content-Security-Policy: nothing loads, nothing runs,
/// forms post only back here, no page can frame them, and the one inline
/// stylesheet is allowed by its hash.
static CONTENT_SECURITY_POLICY: LazyLock<HeaderValue> = LazyLock::new(|| {
    let hash = STANDARD.encode(Sha256::digest(PAGE_CSS.as_bytes()));
    let policy = format!(
        "default-src 'none'; style-src 'sha256-{hash}'; form-action 'self'; \
         frame-ancestors 'none'; base-uri 'none'"
    );
    HeaderValue::from_str(&policy)
        .unwrap_or_else(|_| HeaderValue::from_static("default-src 'none'"))
});

/// One step's form.
#[derive(Template)]
#[template(path = "form.html")]
struct FormPage<'a> {
    css: &'a str,
    fields: &'a [Field],
}

/// Where a submitted form goes next. A redirect answering a form post is
/// held to the form page's `form-action 'self'` by browsers, which would
/// block the provider's consent page and Macro's callback; a page that
/// navigates on its own is not.
#[derive(Template)]
#[template(path = "continue.html")]
struct ContinuePage<'a> {
    css: &'a str,
    url: &'a str,
}

/// Where an install started from a vendor's marketplace listing ends
/// (`HostedFlow::callback` sends a stateless callback here).
#[derive(Template)]
#[template(path = "installed.html")]
struct InstalledPage<'a> {
    css: &'a str,
}

/// A hosted route's error, shown in the browser. Its text is fixed per kind:
/// never an error's own message, which can quote the request.
#[derive(Template)]
#[template(path = "error.html")]
struct ErrorPage<'a> {
    css: &'a str,
    title: &'a str,
    message: &'a str,
}

/// How a screen was reached, which decides how a redirect is sent.
#[derive(Clone, Copy)]
enum Arrival {
    /// The page was opened (`GET /connect/{session}`).
    Opened,
    /// A form on the page was posted.
    Submitted,
    /// The browser came back to the OAuth callback.
    Callback,
}

/// `Strict-Transport-Security` on every public response: a year, this host
/// only. No `includeSubDomains`: the connector's hosts sit under a shared
/// parent domain, and the repo's other edges send it without (the website and
/// link-sharing CloudFront policies, the observability proxy).
pub(crate) const STRICT_TRANSPORT_SECURITY: &str = "max-age=31536000";

/// Adds [`STRICT_TRANSPORT_SECURITY`] to every public response: the hosted
/// pages, the CIMD documents and the router's own 404s.
pub(crate) async fn strict_transport_security(mut response: Response) -> Response {
    response.headers_mut().insert(
        header::STRICT_TRANSPORT_SECURITY,
        HeaderValue::from_static(STRICT_TRANSPORT_SECURITY),
    );
    response
}

/// Adds the hosted pages' security headers to every response from them,
/// errors included.
pub(crate) async fn security_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        CONTENT_SECURITY_POLICY.clone(),
    );
    response
}

/// `GET /connect/{session}`: the page was opened. The session ID is the
/// flow's capability, so it is never recorded.
pub(crate) async fn open(State(state): State<EdgeState>, Path(session): Path<String>) -> Response {
    let span = tracing::info_span!(
        "connector.hosted.page",
        connector.input = "start",
        connector.outcome = Empty,
    );
    let session = SessionId(session);
    let screen = traced(span, state.hosted.page(&session, Input::Start)).await;
    screen_response(screen, Arrival::Opened)
}

/// `POST /connect/{session}`: a form on the page was submitted. Every value
/// is a `Secret` from here on; none is logged. A cross-site post is refused
/// before the port is called (see [`cross_site`]).
pub(crate) async fn submit(
    State(state): State<EdgeState>,
    Path(session): Path<String>,
    headers: HeaderMap,
    uri: Uri,
    form: Result<Form<BTreeMap<String, String>>, FormRejection>,
) -> Response {
    if cross_site(&headers, &uri) {
        tracing::info!("a cross-site form post was refused");
        return hosted_error(&Error::Invalid("cross-site form post".into()));
    }
    let Ok(Form(values)) = form else {
        return hosted_error(&Error::Invalid("send the form as a urlencoded body".into()));
    };
    let span = tracing::info_span!(
        "connector.hosted.page",
        connector.input = "form",
        connector.fields = values.len(),
        connector.outcome = Empty,
    );
    let values = values
        .into_iter()
        .map(|(name, value)| (name, Secret(value)))
        .collect();
    let session = SessionId(session);
    let screen = traced(span, state.hosted.page(&session, Input::Form(values))).await;
    screen_response(screen, Arrival::Submitted)
}

/// Whether a form post came from another site. The form only ever posts to
/// its own URL, so:
///
/// - `Sec-Fetch-Site` (every current browser sends it) must be `same-origin`
///   or `none`; anything else (`same-site`, `cross-site`) is refused.
/// - Without it, an `Origin` naming a real origin must have the request's
///   own host (`Host`, or the HTTP/2 authority), port included. `Origin:
///   null` passes: the pages' `Referrer-Policy: no-referrer` makes browsers
///   send `null` on their own form posts.
/// - Neither header (not a browser, or a very old one) passes: the connector
///   sets no cookies, so a forged post carries no ambient authority, and a
///   client that knows the session can post directly anyway.
///
/// This is defense in depth; the session in the path is the capability.
fn cross_site(headers: &HeaderMap, uri: &Uri) -> bool {
    if let Some(site) = headers.get("sec-fetch-site") {
        return !matches!(site.as_bytes(), b"same-origin" | b"none");
    }
    let Some(origin) = headers.get(header::ORIGIN) else {
        return false;
    };
    let Ok(origin) = origin.to_str() else {
        return true;
    };
    if origin == "null" {
        return false;
    }
    let Ok(origin) = Url::parse(origin) else {
        return true;
    };
    let host = match headers.get(header::HOST) {
        Some(host) => host.to_str().ok(),
        None => uri.authority().map(|authority| authority.as_str()),
    };
    let (Some(host), Some(origin_host)) = (host, origin.host_str()) else {
        return true;
    };
    let origin_authority = match origin.port() {
        Some(port) => format!("{origin_host}:{port}"),
        None => origin_host.to_owned(),
    };
    !origin_authority.eq_ignore_ascii_case(host)
}

/// `GET /v1/oauth/callback`: the provider sent the browser back. The query
/// (`code`, `state`) is never recorded.
pub(crate) async fn callback(
    State(state): State<EdgeState>,
    query: Result<Query<BTreeMap<String, String>>, QueryRejection>,
) -> Response {
    let Ok(Query(query)) = query else {
        return hosted_error(&Error::Invalid("bad callback query".into()));
    };
    let span = tracing::info_span!("connector.hosted.callback", connector.outcome = Empty);
    let screen = traced(span, state.hosted.callback(query)).await;
    screen_response(screen, Arrival::Callback)
}

/// `GET /installed`: the end of a marketplace install. Static; no port call.
pub(crate) async fn installed() -> Response {
    render(&InstalledPage { css: PAGE_CSS })
}

/// `GET /v1/oauth/client-metadata.json`: the document for the request's
/// host, byte for byte. The host comes from `Host` (HTTP/1.1) or the URI's
/// authority (HTTP/2), never from a forwarding header.
pub(crate) async fn client_metadata(
    State(state): State<EdgeState>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    client_metadata_for(&state, &headers, &uri, None)
}

/// `GET /v1/oauth/clients/{partition}/client-metadata.json`: one of Macro
/// Connect's per-customer CIMD documents, served the same way.
pub(crate) async fn partition_client_metadata(
    State(state): State<EdgeState>,
    Path(partition): Path<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    client_metadata_for(&state, &headers, &uri, Some(&partition))
}

fn client_metadata_for(
    state: &EdgeState,
    headers: &HeaderMap,
    uri: &Uri,
    partition: Option<&str>,
) -> Response {
    let host = match headers.get(header::HOST) {
        Some(host) => host.to_str().ok(),
        None => uri.authority().map(|authority| authority.as_str()),
    };
    let Some(host) = host else {
        return error_response(&Error::Invalid("no Host".into()));
    };

    match state
        .client_metadata
        .client_metadata_document(host, partition)
    {
        Ok(document) => (
            [
                (
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/json"),
                ),
                (
                    header::X_CONTENT_TYPE_OPTIONS,
                    HeaderValue::from_static("nosniff"),
                ),
            ],
            document,
        )
            .into_response(),
        Err(error) => error_response(&error),
    }
}

/// What the browser gets for a screen.
fn screen_response(screen: connector_core::model::Result<Screen>, arrival: Arrival) -> Response {
    let screen = match screen {
        Ok(screen) => screen,
        Err(error) => return hosted_error(&error),
    };

    match screen {
        Screen::Step(Step::Form(fields)) => {
            // A form posts back to the page's own URL. The callback's URL
            // takes no post and names no session, so a form can't be shown
            // there.
            if let Arrival::Callback = arrival {
                tracing::error!(screen = "form", "a callback answered with a form");
                return hosted_error(&Error::Unavailable);
            }
            render(&FormPage {
                css: PAGE_CSS,
                fields: &fields,
            })
        }
        Screen::Step(Step::Redirect(url)) | Screen::Done { redirect: url } => {
            redirect(&url, arrival)
        }
    }
}

/// Sends the browser to `url`: a 303, or after a form post a page that
/// navigates there itself (see [`ContinuePage`]). Only http(s) URLs.
fn redirect(url: &Url, arrival: Arrival) -> Response {
    if !matches!(url.scheme(), "https" | "http") {
        tracing::error!(
            scheme = url.scheme(),
            "a screen redirects to a non-http URL"
        );
        return hosted_error(&Error::Unavailable);
    }

    match arrival {
        Arrival::Submitted => render(&ContinuePage {
            css: PAGE_CSS,
            url: url.as_str(),
        }),
        Arrival::Opened | Arrival::Callback => match HeaderValue::from_str(url.as_str()) {
            Ok(location) => (StatusCode::SEE_OTHER, [(header::LOCATION, location)]).into_response(),
            Err(_) => hosted_error(&Error::Unavailable),
        },
    }
}

/// A hosted page as HTML.
fn render(page: &impl Template) -> Response {
    match page.render() {
        Ok(html) => (
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            )],
            html,
        )
            .into_response(),
        Err(error) => {
            tracing::error!(error = ?error, "failed to render a hosted page");
            hosted_error(&Error::Unavailable)
        }
    }
}

/// The browser's answer to a hosted route's `error`: the service's status
/// and error headers, and a small page with a fixed message for its kind.
fn hosted_error(error: &Error) -> Response {
    let (title, message) = match error {
        Error::NotFound => (
            "This link has expired",
            "This connection link is no longer valid. Go back to Macro and start again.",
        ),
        Error::Invalid(_) => (
            "Something didn't match",
            "This connection couldn't be completed. Go back to Macro and start again.",
        ),
        Error::RateLimited { .. } => (
            "Too many attempts",
            "Wait a minute, then go back to Macro and try again.",
        ),
        Error::NeedsReauth(_) | Error::MissingScope { .. } => (
            "The app didn't grant access",
            "Go back to Macro and connect the app again.",
        ),
        Error::Unavailable => (
            "Something went wrong",
            "We couldn't finish connecting the app. Try again in a few minutes.",
        ),
    };
    let page = ErrorPage {
        css: PAGE_CSS,
        title,
        message,
    };
    let mut response = match page.render() {
        Ok(html) => (
            status(error),
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            )],
            html,
        )
            .into_response(),
        Err(render_error) => {
            tracing::error!(error = ?render_error, "failed to render the hosted error page");
            (status(error), message).into_response()
        }
    };
    add_error_headers(&mut response, error);
    response
}
