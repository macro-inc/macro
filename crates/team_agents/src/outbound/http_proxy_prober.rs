//! Checks a residential proxy from Macro's side: a request to Macro's
//! gateway through it. An answer from the gateway passes, whatever its
//! status; a refused sign-in, an unreachable proxy or a timeout fails. To an
//! `http://` gateway (local stacks) the request goes to the proxy as a plain
//! absolute-URI request, and a proxy that can't sign the caller in or reach
//! the gateway answers it itself, so its own failure statuses (407, 502,
//! 503, 504) fail too. To an `https://` gateway a refused `CONNECT` is
//! already an error, and any status comes from the gateway through the
//! tunnel, so a gateway outage doesn't mark the whole pool bad.
//!
//! reqwest sets proxies per client, not per request, so each check builds a
//! client for its proxy; a round checks a bounded few. Nothing here logs the
//! proxy's host or sign-in: an error from reqwest can name the proxy, so
//! only its kind is recorded.

use std::time::Duration;

use macro_service_urls::{ApiGatewayUrl, Url};
use reqwest::{Client, Proxy};

use crate::domain::browser_network::{ProxyScheme, ProxyUpstream};
use crate::domain::browser_proxies::ProxyProber;

#[cfg(test)]
mod test;

/// How long one check may take, connect and answer together.
const CHECK_TIMEOUT: Duration = Duration::from_secs(15);

/// Why the prober could not be built.
#[derive(Debug, thiserror::Error)]
pub enum HttpProxyProberError {
    /// The gateway's URL isn't configured or isn't a URL.
    #[error("the api gateway url is unusable")]
    GatewayUrl,
}

/// [`ProxyProber`] over HTTP to Macro's gateway.
#[derive(Clone)]
pub struct HttpProxyProber {
    gateway: Url,
}

impl HttpProxyProber {
    /// Check against Macro's gateway, resolved now.
    pub fn new() -> Result<Self, HttpProxyProberError> {
        let gateway = ApiGatewayUrl::new()
            .map_err(|_| HttpProxyProberError::GatewayUrl)?
            .parse_url()
            .map_err(|_| HttpProxyProberError::GatewayUrl)?;
        Ok(Self { gateway })
    }

    fn client(upstream: &ProxyUpstream) -> Result<Client, reqwest::Error> {
        // socks5h: hostnames resolve at the proxy, as the computer's
        // forwarder has them resolved.
        let scheme = match upstream.scheme {
            ProxyScheme::Http => "http",
            ProxyScheme::Https => "https",
            ProxyScheme::Socks5 => "socks5h",
        };
        let proxy = Proxy::all(format!("{scheme}://{}:{}", upstream.host, upstream.port))?
            .basic_auth(upstream.username.expose(), upstream.password.expose());
        Client::builder()
            .proxy(proxy)
            .timeout(CHECK_TIMEOUT)
            .build()
    }
}

/// Statuses a proxy answers with itself when it can't sign the caller in
/// or reach the gateway.
const PROXY_FAILURE_STATUSES: [reqwest::StatusCode; 4] = [
    reqwest::StatusCode::PROXY_AUTHENTICATION_REQUIRED,
    reqwest::StatusCode::BAD_GATEWAY,
    reqwest::StatusCode::SERVICE_UNAVAILABLE,
    reqwest::StatusCode::GATEWAY_TIMEOUT,
];

/// Why a check failed: a fixed category, never the error's text (it can
/// name the proxy).
enum Failure {
    Request(&'static str),
    ProxyStatus(reqwest::StatusCode),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Request(kind) => formatter.write_str(kind),
            Self::ProxyStatus(status) => write!(formatter, "proxy_status_{}", status.as_u16()),
        }
    }
}

fn failure_kind(error: &reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "timeout"
    } else if error.is_connect() {
        "connect"
    } else if error.is_builder() {
        "builder"
    } else {
        "request"
    }
}

impl ProxyProber for HttpProxyProber {
    #[tracing::instrument(
        name = "team_agents.browser_proxies.probe",
        skip_all,
        fields(scheme = %upstream.scheme, passed = tracing::field::Empty, failure = tracing::field::Empty)
    )]
    async fn passes(&self, upstream: &ProxyUpstream) -> bool {
        let span = tracing::Span::current();
        let response = match Self::client(upstream) {
            Ok(client) => {
                let mut headers = reqwest::header::HeaderMap::new();
                macro_tower_layers::inject_trace_headers(&mut headers);
                client
                    .get(self.gateway.clone())
                    .headers(headers)
                    .send()
                    .await
            }
            Err(error) => Err(error),
        };
        // Only a plain-HTTP request is answered by the proxy itself.
        let proxy_answers = self.gateway.scheme() == "http";
        let outcome = match response {
            Ok(response)
                if proxy_answers && PROXY_FAILURE_STATUSES.contains(&response.status()) =>
            {
                Err(Failure::ProxyStatus(response.status()))
            }
            Ok(_) => Ok(()),
            Err(error) => Err(Failure::Request(failure_kind(&error))),
        };

        match outcome {
            Ok(()) => {
                span.record("passed", true);
                true
            }
            Err(failure) => {
                span.record("passed", false);
                span.record("failure", tracing::field::display(failure));
                false
            }
        }
    }
}
