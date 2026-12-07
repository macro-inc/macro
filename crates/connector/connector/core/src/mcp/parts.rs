//! The parts of an MCP provider spec besides the connect method.
//!
//! - `McpIdentify`: proves a new token with the MCP handshake (`handshake`).
//!   MCP has no standard "who am I": the account is what a definition's
//!   identify tool says, else what the authorization server said at connect
//!   (`account`), else the server itself.
//! - `McpEndpoints`: the host lock. `/` is the server URL; any other path
//!   stays on the server's origin, so the token goes nowhere else.
//! - `McpSigner`: `Authorization: Bearer`.
//! - `McpClassify`: 401 is `Expired`; a 403 whose Bearer challenge says
//!   `insufficient_scope` is `MissingScope` with the challenged scopes.
//! - `McpRefresher`, `McpRevoker`: at the saved issuer's endpoints, found
//!   again through the discovery cache, as the client that issued the grant.

use async_trait::async_trait;
use bytes::Bytes;
use url::Url;

use super::account::{ACCOUNT_ID, ACCOUNT_LABEL, Named};
use super::challenge::bearer;
use super::client::issuing_client;
use super::handshake::{IdentifyTool, prove_token, retry_after};
use super::oauth::{TokenOutcome, form_request, sensitive, token_request};
use super::server_url::{canonical_server_url, text};
use super::{ISSUER, McpDeps, RESOURCE, SERVER_URL};
use crate::conventions::issuing_client as issuing_client_id;
use crate::model::{Account, AccountId, ConnectionConfig, Credential, Error, OAuthClient, Result};
use crate::ports::outbound::Transport;
use crate::provider::{
    Classify, Endpoints, Identify, Identity, Refreshed, Refresher, Revocation, Revoker, Signer,
    Upstream, Verdict,
};

const INSUFFICIENT_SCOPE: &str = "insufficient_scope";
/// The one refusal that means the grant is gone for good. A refused client
/// (`invalid_client`, `unauthorized_client`) is the service's problem, not
/// the user's: it must not flip every connection at the issuer to
/// NeedsReauth.
const REVOKED_ERROR: &str = "invalid_grant";
const CLIENT_ERRORS: [&str; 2] = ["invalid_client", "unauthorized_client"];

/// The connection's server: the spec's own, else the saved `server_url`.
fn server_of(fixed: Option<&Url>, config: &ConnectionConfig) -> Result<Url> {
    match (fixed, config.0.get(SERVER_URL)) {
        (Some(server), _) => Ok(server.clone()),
        (None, Some(saved)) => canonical_server_url(saved),
        (None, None) => Err(Error::Invalid(
            "the MCP connection has no server_url".into(),
        )),
    }
}

fn config_get<'a>(config: &'a ConnectionConfig, key: &str) -> Result<&'a str> {
    config
        .0
        .get(key)
        .map(String::as_str)
        .ok_or_else(|| Error::Invalid(format!("the MCP connection has no {key}")))
}

pub(crate) struct McpIdentify {
    fixed: Option<Url>,
    tool: Option<IdentifyTool>,
}

impl McpIdentify {
    pub(crate) fn new(fixed: Option<Url>, tool: Option<IdentifyTool>) -> Self {
        McpIdentify { fixed, tool }
    }
}

#[async_trait]
impl Identify for McpIdentify {
    async fn identify(
        &self,
        upstream: &dyn Upstream,
        config: &ConnectionConfig,
    ) -> Result<Identity> {
        let server = server_of(self.fixed.as_ref(), config)?;
        let from_tool = prove_token(upstream, self.tool.as_ref()).await?;
        let from_server = || {
            let id = config.0.get(ACCOUNT_ID)?.clone();
            let label = config
                .0
                .get(ACCOUNT_LABEL)
                .cloned()
                .unwrap_or_else(|| id.clone());
            Some(Named { id, label })
        };
        let account = match from_tool.or_else(from_server) {
            Some(named) => Account {
                id: AccountId(named.id),
                label: named.label,
            },
            // No one named: the account is the server itself.
            None => Account {
                id: AccountId(text(&server)),
                label: server.host_str().unwrap_or_default().to_owned(),
            },
        };
        Ok(Identity {
            account,
            config: ConnectionConfig::default(),
        })
    }
}

pub(crate) struct McpEndpoints {
    fixed: Option<Url>,
}

impl McpEndpoints {
    pub(crate) fn new(fixed: Option<Url>) -> Self {
        McpEndpoints { fixed }
    }
}

impl Endpoints for McpEndpoints {
    fn resolve(&self, config: &ConnectionConfig, uri: &http::Uri) -> Result<Url> {
        let server = server_of(self.fixed.as_ref(), config)?;
        let leaves = || Error::Invalid("the request leaves the MCP server".into());

        let url = if uri.scheme().is_some() || uri.authority().is_some() {
            Url::parse(&uri.to_string()).map_err(|_| leaves())?
        } else {
            let mut url = server.clone();
            if uri.path() != "/" && !uri.path().is_empty() {
                url.set_path(uri.path());
            }
            url.set_query(uri.query());
            url
        };
        if url.origin() != server.origin() || url.scheme() != "https" {
            return Err(leaves());
        }
        Ok(url)
    }
}

pub(crate) struct McpSigner;

impl Signer for McpSigner {
    fn sign(
        &self,
        c: &Credential,
        _: &ConnectionConfig,
        req: &mut http::Request<Bytes>,
    ) -> Result<()> {
        let Credential::Token { access, .. } = c else {
            return Err(Error::Invalid(
                "an MCP connection holds a token, not another credential".into(),
            ));
        };
        let value = sensitive(&format!("Bearer {}", access.0))?;
        req.headers_mut().insert(http::header::AUTHORIZATION, value);
        Ok(())
    }
}

pub(crate) struct McpClassify;

impl Classify for McpClassify {
    fn classify(&self, head: &http::response::Parts, _: &[u8]) -> Verdict {
        match head.status.as_u16() {
            401 => Verdict::Expired,
            403 => match bearer(&head.headers) {
                Some(c) if c.param("error") == Some(INSUFFICIENT_SCOPE) => {
                    Verdict::MissingScope(c.scopes())
                }
                // The server's own "no": handed back as it is.
                _ => Verdict::Fine,
            },
            429 => Verdict::RateLimited {
                retry_after_secs: retry_after(&head.headers),
            },
            _ => Verdict::Fine,
        }
    }
}

/// The client that issued the connection's grant (`config["client_id"]`),
/// else the issuer's current one. `None` when it is gone.
async fn grant_client(
    deps: &McpDeps,
    issuer: &str,
    config: &ConnectionConfig,
) -> Result<Option<OAuthClient>> {
    match issuing_client_id(config) {
        Some(id) => issuing_client(deps.clients.as_ref(), issuer, &id).await,
        None => {
            let issuer = super::discovery::https("issuer", issuer)?;
            deps.clients.current(&issuer).await
        }
    }
}

pub(crate) struct McpRefresher {
    deps: McpDeps,
}

impl McpRefresher {
    pub(crate) fn new(deps: McpDeps) -> Self {
        McpRefresher { deps }
    }
}

#[async_trait]
impl Refresher for McpRefresher {
    /// A refresh-token grant at the saved issuer's token endpoint, with
    /// `resource`, as the issuing client. A rotated refresh token replaces
    /// the old one. No refresh token, a vanished client, or `invalid_grant`
    /// is `Revoked`: the user reconnects. Any other refusal (a refused
    /// client included) is `Unavailable` and changes nothing.
    #[tracing::instrument(skip_all, fields(issuer = config.0.get(ISSUER).map(String::as_str).unwrap_or_default()))]
    async fn refresh(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        http: &dyn Transport,
    ) -> Result<Refreshed> {
        let Credential::Token {
            refresh: Some(refresh),
            ..
        } = c
        else {
            return Ok(Refreshed::Revoked);
        };
        let issuer = config_get(config, ISSUER)?;
        let resource = config_get(config, RESOURCE)?;
        let auth = self.deps.discovery.auth_server(http, issuer).await?;
        let Some(client) = grant_client(&self.deps, issuer, config).await? else {
            return Ok(Refreshed::Revoked);
        };

        let outcome = token_request(
            http,
            &auth.token_endpoint,
            &client,
            &[
                ("grant_type", "refresh_token"),
                ("refresh_token", &refresh.0),
                ("resource", resource),
            ],
        )
        .await?;
        match outcome {
            TokenOutcome::Issued(t) => Ok(Refreshed::Fresh(
                t.credential(Some(refresh.clone()), self.deps.clock.now()),
            )),
            TokenOutcome::Refused(e, _) if e == REVOKED_ERROR => Ok(Refreshed::Revoked),
            TokenOutcome::Refused(e, _) => {
                let error_kind = CLIENT_ERRORS
                    .into_iter()
                    .find(|k| *k == e)
                    .unwrap_or("other");
                tracing::warn!(issuer, error_kind, "connector.mcp.refresh_refused");
                Err(Error::Unavailable)
            }
        }
    }
}

pub(crate) struct McpRevoker {
    deps: McpDeps,
}

impl McpRevoker {
    pub(crate) fn new(deps: McpDeps) -> Self {
        McpRevoker { deps }
    }
}

#[async_trait]
impl Revoker for McpRevoker {
    /// RFC 7009, when the authorization server advertises an endpoint
    /// (else `NotRevocable`). Revokes the refresh token (which ends its
    /// access tokens too), else the access token. 200 is revoked (also for
    /// a token already invalid, RFC 7009 section 2.2); 5xx and 429 are
    /// `Unavailable`; any other answer is a refusal (`Invalid`, naming the
    /// OAuth `error` code), and the grant may still be alive.
    async fn revoke(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        http: &dyn Transport,
    ) -> Result<Revocation> {
        let Credential::Token {
            access, refresh, ..
        } = c
        else {
            return Ok(Revocation::NotRevocable);
        };
        let issuer = config_get(config, ISSUER)?;
        let auth = self.deps.discovery.auth_server(http, issuer).await?;
        let Some(endpoint) = &auth.revocation_endpoint else {
            return Ok(Revocation::NotRevocable);
        };
        let Some(client) = grant_client(&self.deps, issuer, config).await? else {
            return Err(Error::Invalid(
                "the client that issued the grant is gone, so it can't be revoked".into(),
            ));
        };
        let (token, hint) = match refresh {
            Some(r) => (&r.0, "refresh_token"),
            None => (&access.0, "access_token"),
        };
        let req = form_request(
            endpoint,
            &client,
            &[("token", token), ("token_type_hint", hint)],
        )?;
        let res = http.send(req).await?;
        let status = res.status();
        if status.is_success() {
            return Ok(Revocation::Revoked);
        }
        if status.is_server_error() || status == http::StatusCode::TOO_MANY_REQUESTS {
            return Err(Error::Unavailable);
        }
        Err(Error::Invalid(format!(
            "the authorization server refused to revoke ({}: {})",
            status.as_u16(),
            oauth_error_code(res.body())
        )))
    }
}

/// The OAuth `error` code of a refusal, if it is a short code (RFC 6749
/// section 5.2 limits it to printable ASCII); never the description.
fn oauth_error_code(body: &[u8]) -> String {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("error")?.as_str().map(str::to_owned))
        .filter(|e| e.len() <= 64 && e.bytes().all(|b| b.is_ascii_graphic()))
        .unwrap_or_else(|| "no error code".into())
}

#[cfg(test)]
mod test;
