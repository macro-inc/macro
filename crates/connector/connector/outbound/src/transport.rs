//! The production [`Transport`]: one configured `reqwest` client, the
//! service's only way out to the internet.
//!
//! - https only, and never to an IP-literal host, a URL carrying credentials
//!   or an internal name (`localhost`, `*.internal`, a single label...):
//!   refused before anything is sent.
//! - Named hosts resolve through [`resolver::PublicResolver`], which refuses a
//!   name if any of its addresses is not public (`egress_guard`).
//! - No redirects (a 3xx comes back as-is), no automatic decompression
//!   (`Content-Encoding` and the bytes pass through untouched), no system
//!   proxy (a proxy would resolve names instead of us).
//! - The request's method, headers and body go out as given. The client adds
//!   only what HTTP needs (`Host`, `Content-Length`) plus `User-Agent` and
//!   `Accept: */*` when the request has none. Nothing else: no
//!   `Authorization`, and no trace headers, since these requests go to third
//!   parties.
//! - A refused destination is `Error::Invalid` (retrying can't help); a
//!   connect, DNS, timeout or broken-body failure is `Error::Unavailable`; a
//!   buffered body over the cap is `Error::Invalid`.
//! - One span per request, with method, host and status only: headers, paths,
//!   queries and bodies carry credentials and are never logged.

use std::time::Duration;

use bytes::Bytes;
use connector_core::model::{Body, BoxError, Error, Result};
use connector_core::ports::outbound::Transport;
use http_body_util::{BodyExt, LengthLimitError, Limited};
use tracing::Instrument;
use url::{Host, Url};

mod resolver;
#[cfg(test)]
mod test;

use resolver::{PublicResolver, RefusedHost};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const SEND_TIMEOUT: Duration = Duration::from_secs(30);
const POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(90);
const MAX_BUFFERED_BODY: usize = 1024 * 1024;
const USER_AGENT: &str = "macro-connector";

/// Names (and their subdomains) that only mean something inside a network.
const INTERNAL_NAMES: &[&str] = &[
    "localhost",
    "local",
    "localdomain",
    "internal",
    "home.arpa",
    "lan",
];

/// How [`ReqwestTransport`] behaves. `Default` is production's.
#[derive(Clone, Debug)]
pub struct TransportConfig {
    /// TCP and TLS setup, per connection.
    pub connect_timeout: Duration,
    /// Longest wait for any read: the response head, then between body
    /// chunks. A stream's idle timeout.
    pub read_timeout: Duration,
    /// Whole exchange, body included, for `send` only. Streams have no
    /// overall limit.
    pub send_timeout: Duration,
    /// How long an unused pooled connection is kept.
    pub pool_idle_timeout: Duration,
    /// Largest body `send` buffers; a longer one is an error, never cut.
    pub max_buffered_body: usize,
    /// Sent when the request has no `User-Agent` of its own.
    pub user_agent: String,
}

impl Default for TransportConfig {
    fn default() -> Self {
        Self {
            connect_timeout: CONNECT_TIMEOUT,
            read_timeout: READ_TIMEOUT,
            send_timeout: SEND_TIMEOUT,
            pool_idle_timeout: POOL_IDLE_TIMEOUT,
            max_buffered_body: MAX_BUFFERED_BODY,
            user_agent: USER_AGENT.to_owned(),
        }
    }
}

/// The transport could not be built (at startup).
#[derive(Debug, thiserror::Error)]
pub enum TransportBuildError {
    /// The system DNS configuration could not be read.
    #[error("DNS resolver: {0}")]
    Dns(#[from] hickory_resolver::net::NetError),
    /// reqwest refused the client settings (a bad user agent, TLS setup).
    #[error("HTTP client: {0}")]
    Client(#[from] reqwest::Error),
}

/// [`Transport`] on one pooled `reqwest` client. Build it once at startup.
pub struct ReqwestTransport {
    client: reqwest::Client,
    send_timeout: Duration,
    max_buffered_body: usize,
}

impl ReqwestTransport {
    /// The production transport.
    pub fn new(config: TransportConfig) -> std::result::Result<Self, TransportBuildError> {
        let client = client_builder(&config, PublicResolver::new()?).build()?;
        Ok(Self::with_client(client, &config))
    }

    fn with_client(client: reqwest::Client, config: &TransportConfig) -> Self {
        Self {
            client,
            send_timeout: config.send_timeout,
            max_buffered_body: config.max_buffered_body,
        }
    }

    /// Checks the destination and turns `req` into reqwest's request,
    /// copying method, headers and body as they are.
    fn prepare(&self, req: http::Request<Bytes>) -> Result<Outgoing> {
        let (parts, body) = req.into_parts();
        let url = Url::parse(&parts.uri.to_string())
            .map_err(|_| Error::Invalid("the request URI is not an absolute URL".into()))?;
        let host = check_destination(&url)?;

        let mut request = reqwest::Request::new(parts.method, url);
        *request.headers_mut() = parts.headers;
        *request.body_mut() = Some(reqwest::Body::from(body));
        Ok(Outgoing { request, host })
    }

    /// Sends and waits for the response head.
    async fn execute(&self, request: reqwest::Request, host: &str) -> Result<reqwest::Response> {
        let response = self
            .client
            .execute(request)
            .await
            .map_err(|error| failure(error, host))?;
        tracing::Span::current().record("http.response.status_code", response.status().as_u16());
        Ok(response)
    }
}

struct Outgoing {
    request: reqwest::Request,
    host: String,
}

// `async_trait` because the port is used as `&dyn Transport`.
#[async_trait::async_trait]
impl Transport for ReqwestTransport {
    async fn send(&self, req: http::Request<Bytes>) -> Result<http::Response<Bytes>> {
        let Outgoing { mut request, host } = self.prepare(req)?;
        let span = tracing::info_span!(
            "connector.transport.send",
            http.request.method = %request.method(),
            server.address = %host,
            http.response.status_code = tracing::field::Empty,
        );
        *request.timeout_mut() = Some(self.send_timeout);

        async {
            let response = self.execute(request, &host).await?;
            let too_long = response
                .content_length()
                .is_some_and(|length| length > self.max_buffered_body as u64);
            if too_long {
                return Err(over_cap(&host, self.max_buffered_body));
            }

            let (head, body) = http::Response::from(response).into_parts();
            let body = Limited::new(body, self.max_buffered_body)
                .collect()
                .await
                .map_err(|error| body_failure(error, &host, self.max_buffered_body))?
                .to_bytes();
            Ok(http::Response::from_parts(head, body))
        }
        .instrument(span)
        .await
    }

    async fn stream(&self, req: http::Request<Bytes>) -> Result<http::Response<Body>> {
        let Outgoing { request, host } = self.prepare(req)?;
        let span = tracing::info_span!(
            "connector.transport.stream",
            http.request.method = %request.method(),
            server.address = %host,
            http.response.status_code = tracing::field::Empty,
        );

        async {
            let response = self.execute(request, &host).await?;
            // reqwest's errors carry the URL, whose query can hold a key.
            let body = |body: reqwest::Body| {
                body.map_err(|error| BoxError::from(error.without_url()))
                    .boxed_unsync()
            };
            Ok(http::Response::from(response).map(body))
        }
        .instrument(span)
        .await
    }
}

/// The settings every client shares, production or test.
fn client_builder(config: &TransportConfig, resolver: PublicResolver) -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .dns_resolver(std::sync::Arc::new(resolver))
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .https_only(true)
        // The workspace turns on reqwest's gzip for every crate; bytes must
        // pass through as the provider sent them.
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd()
        .connect_timeout(config.connect_timeout)
        .read_timeout(config.read_timeout)
        .pool_idle_timeout(config.pool_idle_timeout)
        .user_agent(config.user_agent.as_str())
}

/// The URL's host, if the transport may send there.
fn check_destination(url: &Url) -> Result<String> {
    if url.scheme() != "https" {
        return Err(Error::Invalid(format!(
            "only https URLs are allowed, not {}",
            url.scheme()
        )));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Error::Invalid("a URL must not carry credentials".into()));
    }

    match url.host() {
        Some(Host::Domain(name)) if is_internal_name(name) => {
            Err(Error::Invalid(format!("{name} is not a public host name")))
        }
        Some(Host::Domain(name)) => Ok(name.to_owned()),
        Some(Host::Ipv4(_) | Host::Ipv6(_)) => Err(Error::Invalid(
            "IP address hosts are refused; use a host name".into(),
        )),
        None => Err(Error::Invalid("the URL has no host".into())),
    }
}

/// `localhost`, the internal-only suffixes, and single-label names (the
/// resolver's search domains would turn them into internal hosts).
fn is_internal_name(name: &str) -> bool {
    let name = name.strip_suffix('.').unwrap_or(name);
    if !name.contains('.') {
        return true;
    }

    INTERNAL_NAMES.iter().any(|internal| {
        name == *internal
            || name
                .strip_suffix(internal)
                .is_some_and(|rest| rest.ends_with('.'))
    })
}

/// A failed exchange as the core's error. A destination the resolver refused
/// is `Invalid`; anything else is `Unavailable`.
fn failure(error: reqwest::Error, host: &str) -> Error {
    let error = error.without_url();
    if let Some(refused) = find_source::<RefusedHost>(&error) {
        return Error::Invalid(refused.to_string());
    }

    let kind = if error.is_timeout() {
        "timeout"
    } else if error.is_connect() {
        "connect"
    } else if error.is_body() || error.is_decode() {
        "body"
    } else {
        "request"
    };
    tracing::warn!(host, kind, error = ?error, "outbound request failed");
    Error::Unavailable
}

/// A failure while buffering a body: the cap, or the exchange breaking.
fn body_failure(error: BoxError, host: &str, cap: usize) -> Error {
    if error.downcast_ref::<LengthLimitError>().is_some() {
        return over_cap(host, cap);
    }

    match error.downcast::<reqwest::Error>() {
        Ok(error) => failure(*error, host),
        Err(error) => {
            tracing::warn!(host, kind = "body", error = ?error, "outbound request failed");
            Error::Unavailable
        }
    }
}

fn over_cap(host: &str, cap: usize) -> Error {
    tracing::warn!(host, cap, "outbound response body over the buffered cap");
    Error::Invalid(format!(
        "the response from {host} is larger than {cap} bytes"
    ))
}

fn find_source<'a, E: std::error::Error + 'static>(
    error: &'a (dyn std::error::Error + 'static),
) -> Option<&'a E> {
    let mut current = Some(error);
    while let Some(error) = current {
        if let Some(found) = error.downcast_ref::<E>() {
            return Some(found);
        }
        current = error.source();
    }
    None
}
