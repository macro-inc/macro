//! Checks a residential proxy from Macro's side: a request to Macro's
//! gateway through it. An answer from the gateway passes, whatever its
//! status; a refused sign-in, an unreachable proxy or a timeout fails. To an
//! `http://` gateway (local stacks) the request goes to the proxy as a plain
//! absolute-URI request, and a proxy that can't sign the caller in or reach
//! the gateway answers it itself, so its own failure statuses (407, 502,
//! 503, 504) fail too. To an `https://` gateway a refused `CONNECT` is
//! already an error, and any status comes from the gateway through the
//! tunnel, so a gateway outage doesn't mark the whole pool bad. A check
//! that fails asks the gateway directly too: if that fails as well, the
//! gateway (or Macro's own network) is down for everyone, and the check is
//! inconclusive rather than a strike against the proxy.
//!
//! reqwest sets proxies per client, not per request, so each check builds a
//! client for its proxy; a round checks a bounded few. Nothing here logs the
//! proxy's host or sign-in: an error from reqwest can name the proxy, so
//! only its kind is recorded.

use std::time::Duration;

use api_gateway_url::ApiGatewayUrl;
use reqwest::{Client, Proxy};
use service_url::Url;

use team_agents_core::browser_network::{ProxyScheme, ProxyUpstream};
use team_agents_core::browser_proxies::{ProbeVerdict, ProxyProber};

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
    /// The direct client couldn't be built.
    #[error("the direct http client couldn't be built")]
    Client(#[source] reqwest::Error),
}

/// [`ProxyProber`] over HTTP to Macro's gateway.
#[derive(Clone)]
pub struct HttpProxyProber {
    gateway: Url,
    /// Reaches the gateway without a proxy, to tell a proxy's failure from
    /// the gateway's.
    direct: Client,
}

impl HttpProxyProber {
    /// Check against Macro's gateway, resolved now.
    pub fn new() -> Result<Self, HttpProxyProberError> {
        let gateway = ApiGatewayUrl::new()
            .map_err(|_| HttpProxyProberError::GatewayUrl)?
            .parse_url()
            .map_err(|_| HttpProxyProberError::GatewayUrl)?;
        let direct = Client::builder()
            .timeout(CHECK_TIMEOUT)
            .build()
            .map_err(HttpProxyProberError::Client)?;
        Ok(Self { gateway, direct })
    }

    /// Whether the gateway answers without a proxy.
    async fn gateway_answers(&self) -> bool {
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        self.direct
            .get(self.gateway.clone())
            .headers(headers)
            .send()
            .await
            .is_ok()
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
#[strum(serialize_all = "snake_case")]
enum ProbeFailure {
    /// No answer within [`CHECK_TIMEOUT`].
    Timeout,
    /// The proxy couldn't be reached, or refused the tunnel.
    Connect,
    /// The client for the proxy couldn't be built.
    Builder,
    /// Any other failed request.
    Request,
    /// The proxy answered with one of [`PROXY_FAILURE_STATUSES`] itself.
    ProxyStatus,
}

impl From<&reqwest::Error> for ProbeFailure {
    fn from(error: &reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else if error.is_connect() {
            Self::Connect
        } else if error.is_builder() {
            Self::Builder
        } else {
            Self::Request
        }
    }
}

impl ProxyProber for HttpProxyProber {
    #[tracing::instrument(
        name = "team_agents.browser_proxies.probe",
        skip_all,
        fields(
            scheme = %upstream.scheme,
            verdict = tracing::field::Empty,
            failure = tracing::field::Empty,
            proxy_status = tracing::field::Empty,
        )
    )]
    async fn probe(&self, upstream: &ProxyUpstream) -> ProbeVerdict {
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
                span.record("proxy_status", response.status().as_u16());
                Err(ProbeFailure::ProxyStatus)
            }
            Ok(_) => Ok(()),
            Err(error) => Err(ProbeFailure::from(&error)),
        };

        let verdict = match outcome {
            Ok(()) => ProbeVerdict::Passed,
            Err(failure) => {
                span.record("failure", tracing::field::display(failure));
                if self.gateway_answers().await {
                    ProbeVerdict::Failed
                } else {
                    ProbeVerdict::Inconclusive
                }
            }
        };
        span.record("verdict", tracing::field::display(verdict));
        verdict
    }
}
