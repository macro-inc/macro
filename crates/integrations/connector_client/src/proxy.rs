//! The streaming proxy: a grant's requests to its provider, through the
//! connector (see the [crate docs](crate#the-proxy)).

use bytes::Bytes;
use http::{HeaderMap, HeaderName, header};
use http_body_util::BodyExt as _;
use tracing::Span;
use tracing::field::Empty;
use url::{Position, Url};

use crate::client::{
    Challenge, ConnectorClient, dpop_authorization, resource_challenge, sensitive, service_error,
    traced, transport_error,
};
use crate::proofs::{Actor, DPOP_HEADER};
use crate::wire::{BASE_URL_OVERRIDE, ERROR_HEADER, Secret};
use crate::{Body, BoxError, Error, Result};

/// Hop-by-hop headers (RFC 9110 §7.6.1), dropped from proxied answers.
const HOP_BY_HOP: [&str; 9] = [
    "connection",
    "keep-alive",
    "proxy-connection",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

impl ConnectorClient {
    /// `{connector_proxy_endpoint}/<provider>/<surface>` with no trailing
    /// slash, `provider` checked as one path segment.
    fn provider_root(&self, provider: &str, surface: &str) -> Result<String> {
        let mut root = self.metadata.connector_proxy_endpoint.clone();
        root.set_query(None);
        root.set_fragment(None);
        Ok(format!(
            "{}/{}/{surface}",
            root.as_str().trim_end_matches('/'),
            segment(provider)?
        ))
    }

    /// Where the grant of `provider` reaches its MCP server `server`:
    /// `{connector_proxy_endpoint}/<provider>/mcp/<server>`.
    pub fn mcp_url(&self, provider: &str, server: &str) -> Result<Url> {
        let url = format!(
            "{}/{}",
            self.provider_root(provider, "mcp")?,
            segment(server)?
        );
        Url::parse(&url).map_err(|_| Error::Invalid("not a path the proxy takes".into()))
    }

    /// Where the grant of `provider` reaches the vendor REST path and query
    /// `uri` names (an absolute URI keeps only its path and query):
    /// `{connector_proxy_endpoint}/<provider>/api<path>?<query>`, sent byte
    /// for byte; `Invalid` if the URL type would send anything else.
    pub fn api_url(&self, provider: &str, uri: &http::Uri) -> Result<Url> {
        let path_and_query = match uri.path_and_query().map(|p| p.as_str()) {
            None | Some("") => "/".to_owned(),
            Some(p) if p.starts_with('/') => p.to_owned(),
            Some(p) => format!("/{p}"),
        };
        let root = self.provider_root(provider, "api")?;
        let url = Url::parse(&format!("{root}{path_and_query}"))
            .map_err(|_| Error::Invalid("not a path the proxy takes".into()))?;
        let wanted = format!(
            "{}{path_and_query}",
            Url::parse(&root)
                .map_err(|_| Error::Invalid("not a path the proxy takes".into()))?
                .path()
        );
        if url[Position::BeforePath..] != wanted {
            return Err(Error::Invalid(
                "the path has a dot segment or characters a URL rewrites; \
                 percent-encode them"
                    .into(),
            ));
        }
        Ok(url)
    }

    /// Sends `req` to the REST API of `provider`, the grant `access_token`
    /// is for, through the proxy ([`Self::api_url`]), with a fresh DPoP proof
    /// naming `actor` (audit only). The answer
    /// streams back. A 401 asking for a nonce is retried once with it; a
    /// dead token is [`Error::InvalidToken`].
    pub async fn proxy(
        &self,
        access_token: &Secret,
        actor: &Actor,
        provider: &str,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        let (parts, body) = req.into_parts();
        let span = tracing::info_span!(
            "connector_client.proxy",
            http.request.method = %parts.method,
            http.response.status_code = Empty,
            connector.retried_nonce = Empty,
            connector.outcome = Empty,
        );
        let call = async {
            let url = self.api_url(provider, &parts.uri)?;
            let mut headers = parts.headers;
            headers.remove(header::AUTHORIZATION);
            headers.remove(header::HOST);
            headers.remove(DPOP_HEADER);
            // The proxy refuses it on these paths.
            headers.remove(BASE_URL_OVERRIDE);
            headers.insert(header::AUTHORIZATION, dpop_authorization(access_token)?);
            macro_tower_layers::inject_trace_headers(&mut headers);

            let mut retried = false;
            let response = loop {
                let proof = self
                    .resource_proof(&parts.method, &url, access_token, actor)
                    .await?;
                let mut sent = headers.clone();
                sent.insert(DPOP_HEADER, sensitive(&proof)?);
                let response = self
                    .http
                    .request(parts.method.clone(), url.clone())
                    .headers(sent)
                    .body(body.clone())
                    .send()
                    .await
                    .map_err(transport_error)?;
                let fresh_nonce = self.nonces.observe(&url, response.headers());
                let challenge = resource_challenge(response.status(), response.headers());
                if challenge == Some(Challenge::UseNonce) && fresh_nonce && !retried {
                    retried = true;
                    continue;
                }
                if challenge.is_some() {
                    return Err(Error::InvalidToken);
                }
                break response;
            };
            let span = Span::current();
            span.record("http.response.status_code", response.status().as_u16());
            span.record("connector.retried_nonce", retried);
            if response.headers().contains_key(ERROR_HEADER) {
                let status = response.status();
                let headers = response.headers().clone();
                let body = response.bytes().await.map_err(transport_error)?;
                return Err(service_error(status, &headers, &body).unwrap_or(Error::Unavailable));
            }
            let response: http::Response<reqwest::Body> = response.into();
            let (mut head, body) = response.into_parts();
            strip_hop_by_hop(&mut head.headers);
            head.headers.remove(crate::proofs::DPOP_NONCE);
            let body: Body = body.map_err(|e| -> BoxError { Box::new(e) }).boxed_unsync();
            Ok(http::Response::from_parts(head, body))
        };
        traced(span, call).await
    }
}

/// `value` as one proxy path segment: a provider id or MCP server name,
/// never empty, a dot segment, or anything a URL would escape or split.
fn segment(value: &str) -> Result<&str> {
    let plain = !value.is_empty()
        && value != "."
        && value != ".."
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if plain {
        Ok(value)
    } else {
        Err(Error::Invalid("not a provider id or server name".into()))
    }
}

/// Drops the hop-by-hop headers, and any header the `Connection` header names.
pub(crate) fn strip_hop_by_hop(headers: &mut HeaderMap) {
    let named: Vec<HeaderName> = headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .filter_map(|name| HeaderName::try_from(name.trim()).ok())
        .collect();
    for name in named {
        headers.remove(name);
    }
    for name in HOP_BY_HOP {
        headers.remove(name);
    }
}

#[cfg(test)]
mod test;
