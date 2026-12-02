//! Checks a residential proxy from Macro's side: a request to Macro's
//! gateway through it. Any HTTP answer passes, since the tunnel works;
//! a refused sign-in, an unreachable proxy or a timeout fails.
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
        let outcome = match Self::client(upstream) {
            Ok(client) => {
                let mut headers = reqwest::header::HeaderMap::new();
                macro_tower_layers::inject_trace_headers(&mut headers);
                client
                    .get(self.gateway.clone())
                    .headers(headers)
                    .send()
                    .await
                    .map(|_| ())
            }
            Err(error) => Err(error),
        };

        match outcome {
            Ok(()) => {
                span.record("passed", true);
                true
            }
            Err(error) => {
                span.record("passed", false);
                span.record("failure", failure_kind(&error));
                false
            }
        }
    }
}
