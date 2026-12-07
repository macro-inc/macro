//! The OAuth 2.0 token endpoint, and the parts built on it: the refresh-token
//! and client-credentials refreshers, and the RFC 7009 revoker.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use http::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use serde_json::Value;

use super::call::sensitive;
use super::invalid;
use super::template::UrlTemplate;
use crate::conventions::issuing_client;
use crate::model::{
    ClientAuth, ClientId, ClientSet, ConnectionConfig, Credential, Error, OAuthClient, ProviderId,
    Result, Scope, Secret,
};
use crate::ports::outbound::{Clock, Transport};
use crate::provider::{Refreshed, Refresher, Revocation, Revoker};

const FORM: &str = "application/x-www-form-urlencoded";
const JSON: &str = "application/json";

/// How a token request is written. The standard is a form with the client's
/// own authentication style; hooks pick the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TokenStyle {
    /// RFC 6749: a form body; the client authenticates as its `ClientAuth` says.
    Form,
    /// A JSON body, HTTP Basic with the raw ID and secret (Notion).
    JsonBasic,
    /// A JSON body holding `client_id` and `client_secret` (Atlassian).
    JsonPost,
}

/// A token endpoint, with where the token sits in its answer.
#[derive(Clone)]
pub(crate) struct TokenEndpoint {
    pub(crate) url: UrlTemplate,
    pub(crate) style: TokenStyle,
    /// `token_path` split on `.`: `["authed_user", "access_token"]` for Slack.
    /// The object holding the access token also holds `refresh_token`,
    /// `expires_in` and `scope`. Empty means the top-level `access_token`.
    pub(crate) token_path: Vec<String>,
}

/// What a token endpoint said.
pub(crate) enum TokenAnswer {
    Tokens(Tokens),
    /// An OAuth error code: `invalid_grant`, `invalid_client`…
    Refused(String),
}

pub(crate) struct Tokens {
    pub(crate) access: Secret,
    pub(crate) refresh: Option<Secret>,
    pub(crate) expires_in: Option<u64>,
    /// The scopes granted, if the server said.
    pub(crate) scope: Option<String>,
    /// The whole answer, for `token_config` pointers.
    pub(crate) body: Value,
}

impl Tokens {
    pub(crate) fn into_credential(self, now: u64, keep_refresh: Option<&Secret>) -> Credential {
        Credential::Token {
            access: self.access,
            refresh: self.refresh.or_else(|| keep_refresh.cloned()),
            expires_at: self.expires_in.map(|s| now.saturating_add(s)),
        }
    }
}

/// Scopes as a server lists them: space-separated (RFC 6749), or
/// comma-separated (Slack, Linear).
pub(crate) fn split_scopes(s: &str) -> Vec<Scope> {
    s.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .map(|s| Scope(s.to_owned()))
        .collect()
}

fn form_encode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// `Authorization: Basic` for a client; `encode` form-encodes each half
/// first (RFC 6749 §2.3.1).
pub(crate) fn basic_header(id: &str, secret: &str, encode: bool) -> String {
    let pair = if encode {
        format!("{}:{}", form_encode(id), form_encode(secret))
    } else {
        format!("{id}:{secret}")
    };
    format!("Basic {}", STANDARD.encode(pair))
}

impl TokenEndpoint {
    /// POSTs to the endpoint and reads the JSON answer. `values` fill the
    /// URL's placeholders. Transport errors, 429 and 5xx are `Unavailable`.
    pub(crate) async fn send(
        &self,
        values: &BTreeMap<String, String>,
        client: &OAuthClient,
        params: &[(&str, &str)],
        http: &dyn Transport,
    ) -> Result<(http::StatusCode, Value)> {
        let url = self.url.fill(values)?;
        let mut params = params.to_vec();
        let secret = client.secret.as_ref().map(|s| s.0.as_str());
        let mut req = http::Request::post(url.as_str()).header(ACCEPT, JSON);
        let body = match self.style {
            TokenStyle::Form => {
                match (client.auth, secret) {
                    (ClientAuth::Basic, Some(secret)) => {
                        req = req.header(
                            AUTHORIZATION,
                            sensitive(&basic_header(&client.id.0, secret, true))?,
                        );
                    }
                    (ClientAuth::Post, Some(secret)) => {
                        params.extend([
                            ("client_id", client.id.0.as_str()),
                            ("client_secret", secret),
                        ]);
                    }
                    (ClientAuth::None, _) => params.push(("client_id", client.id.0.as_str())),
                    (_, None) => return Err(Error::Unavailable),
                }
                req = req.header(CONTENT_TYPE, FORM);
                url::form_urlencoded::Serializer::new(String::new())
                    .extend_pairs(params)
                    .finish()
            }
            TokenStyle::JsonBasic | TokenStyle::JsonPost => {
                let secret = secret.ok_or(Error::Unavailable)?;
                if self.style == TokenStyle::JsonBasic {
                    req = req.header(
                        AUTHORIZATION,
                        sensitive(&basic_header(&client.id.0, secret, false))?,
                    );
                } else {
                    params.extend([
                        ("client_id", client.id.0.as_str()),
                        ("client_secret", secret),
                    ]);
                }
                req = req.header(CONTENT_TYPE, JSON);
                let object: serde_json::Map<String, Value> = params
                    .iter()
                    .map(|(k, v)| ((*k).to_owned(), Value::String((*v).to_owned())))
                    .collect();
                Value::Object(object).to_string()
            }
        };
        let req = req
            .body(Bytes::from(body))
            .map_err(|_| Error::Unavailable)?;
        let res = http.send(req).await?;
        let status = res.status();
        if status.is_server_error() || status == http::StatusCode::TOO_MANY_REQUESTS {
            return Err(Error::Unavailable);
        }
        Ok((
            status,
            serde_json::from_slice(res.body()).unwrap_or(Value::Null),
        ))
    }

    /// `send`, then finds the tokens. OAuth errors are `Refused`.
    pub(crate) async fn post(
        &self,
        values: &BTreeMap<String, String>,
        client: &OAuthClient,
        params: &[(&str, &str)],
        http: &dyn Transport,
    ) -> Result<TokenAnswer> {
        let (status, json) = self.send(values, client, params, http).await?;
        let error = json.get("error").and_then(Value::as_str).map(str::to_owned);
        if !status.is_success() {
            return Ok(TokenAnswer::Refused(
                error.unwrap_or_else(|| format!("http_{}", status.as_u16())),
            ));
        }
        let (holder, field) = match self.token_path.split_last() {
            Some((last, parents)) => (
                parents.iter().try_fold(&json, |v, k| v.get(k)),
                last.as_str(),
            ),
            None => (Some(&json), "access_token"),
        };
        let access = holder
            .and_then(|h| h.get(field))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());
        let (Some(holder), Some(access)) = (holder, access) else {
            // Slack answers 200 with `ok: false` and an `error`.
            return match error {
                Some(e) => Ok(TokenAnswer::Refused(e)),
                None => Err(invalid("the token response has no access token")),
            };
        };
        let expires_in = holder
            .get("expires_in")
            .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()));
        Ok(TokenAnswer::Tokens(Tokens {
            access: Secret(access.into()),
            refresh: holder
                .get("refresh_token")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(|s| Secret(s.into())),
            expires_in,
            scope: holder
                .get("scope")
                .and_then(Value::as_str)
                .map(str::to_owned),
            body: json.clone(),
        }))
    }
}

/// The client that issued a grant: the one the pipelines put in the
/// connection's config (`conventions::ISSUING_CLIENT_KEY`), current or
/// retired, else the current one. A client the secrets no longer hold is
/// `Unavailable`: Macro's configuration is wrong, not the user's grant.
pub(crate) fn issuing<'a>(
    clients: &'a ClientSet,
    config: &ConnectionConfig,
) -> Result<&'a OAuthClient> {
    match issuing_client(config) {
        Some(id) => clients.by_id(&id).ok_or_else(|| {
            tracing::error!(
                client_id = %id.0,
                "a grant names an OAuth client the provider secrets don't hold"
            );
            Error::Unavailable
        }),
        None => Ok(&clients.current),
    }
}

/// A token endpoint's refusal as a fixed kind, for logs: the vendor's own
/// error text is never logged.
pub(crate) fn refusal_kind(error: &str) -> &'static str {
    match error {
        "invalid_client" => "invalid_client",
        "unauthorized_client" => "unauthorized_client",
        "invalid_grant" => "invalid_grant",
        _ => "other",
    }
}

/// `grant_type=refresh_token`, on the client that issued the grant. Keeps
/// the old refresh token when the server doesn't rotate it. Only
/// `invalid_grant` means the user's grant is gone; any other refusal
/// (`invalid_client`: Macro's own secret is wrong) is an outage, so it must
/// not mark every user's connection as needing reauth.
pub(crate) struct RefreshToken {
    /// Named in the warning when Macro's own client is refused.
    pub(crate) provider: ProviderId,
    pub(crate) endpoint: TokenEndpoint,
    pub(crate) clients: ClientSet,
    pub(crate) clock: Arc<dyn Clock>,
}

#[async_trait]
impl Refresher for RefreshToken {
    async fn refresh(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        http: &dyn Transport,
    ) -> Result<Refreshed> {
        let Credential::Token { refresh, .. } = c else {
            return Err(Error::Unavailable);
        };
        let Some(old) = refresh else {
            return Ok(Refreshed::Revoked);
        };
        let client = issuing(&self.clients, config)?;
        let params = [
            ("grant_type", "refresh_token"),
            ("refresh_token", old.0.as_str()),
        ];
        match self.endpoint.post(&config.0, client, &params, http).await? {
            TokenAnswer::Tokens(t) => Ok(Refreshed::Fresh(
                t.into_credential(self.clock.now(), Some(old)),
            )),
            TokenAnswer::Refused(e) if e == "invalid_grant" => Ok(Refreshed::Revoked),
            TokenAnswer::Refused(e) => {
                tracing::warn!(
                    provider = %self.provider.0,
                    oauth_error = refusal_kind(&e),
                    "the token endpoint refused a refresh on Macro's client; nothing changed"
                );
                Err(Error::Unavailable)
            }
        }
    }
}

/// `grant_type=client_credentials`, with the user's own client (kept in
/// `Credential::ClientCredentials`). Unlike every other refresher, here
/// `invalid_client` and `unauthorized_client` mean `Revoked`: the client is
/// the user's, not Macro's, so its refusal is the user's grant ending (the
/// client was deleted or its secret rotated; design, "form
/// client_credentials"), and no other user's connection depends on it.
pub(crate) struct ClientCredentialsGrant {
    pub(crate) endpoint: TokenEndpoint,
    pub(crate) clock: Arc<dyn Clock>,
}

impl ClientCredentialsGrant {
    /// A credential with a fresh token, or `None` when the client is refused.
    pub(crate) async fn mint(
        &self,
        values: &BTreeMap<String, String>,
        client_id: &str,
        secret: &Secret,
        http: &dyn Transport,
    ) -> Result<Option<Credential>> {
        let client = OAuthClient {
            id: ClientId(client_id.to_owned()),
            secret: Some(secret.clone()),
            auth: ClientAuth::Basic,
        };
        let params = [("grant_type", "client_credentials")];
        match self.endpoint.post(values, &client, &params, http).await? {
            TokenAnswer::Tokens(t) => {
                let at = self
                    .clock
                    .now()
                    .saturating_add(t.expires_in.unwrap_or(DEFAULT_TOKEN_TTL_SECS));
                Ok(Some(Credential::ClientCredentials {
                    client_id: client_id.to_owned(),
                    client_secret: secret.clone(),
                    token: Some((t.access, at)),
                }))
            }
            TokenAnswer::Refused(e) if e == "invalid_client" || e == "unauthorized_client" => {
                Ok(None)
            }
            TokenAnswer::Refused(_) => Err(Error::Unavailable),
        }
    }
}

/// A token whose lifetime the server didn't say is used for an hour, then
/// minted again.
pub(crate) const DEFAULT_TOKEN_TTL_SECS: u64 = 3600;

#[async_trait]
impl Refresher for ClientCredentialsGrant {
    async fn refresh(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        http: &dyn Transport,
    ) -> Result<Refreshed> {
        let Credential::ClientCredentials {
            client_id,
            client_secret,
            ..
        } = c
        else {
            return Err(Error::Unavailable);
        };
        Ok(
            match self.mint(&config.0, client_id, client_secret, http).await? {
                Some(c) => Refreshed::Fresh(c),
                None => Refreshed::Revoked,
            },
        )
    }
}

/// RFC 7009 token revocation, authenticated as the issuing client. Revokes
/// the refresh token when there is one (which ends the whole grant), else
/// the access token.
pub(crate) struct Rfc7009 {
    pub(crate) endpoint: TokenEndpoint,
    pub(crate) clients: ClientSet,
}

#[async_trait]
impl Revoker for Rfc7009 {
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
        let (token, hint) = match refresh {
            Some(r) => (r, "refresh_token"),
            None => (access, "access_token"),
        };
        let client = issuing(&self.clients, config)?;
        let params = [("token", token.0.as_str()), ("token_type_hint", hint)];
        // 200 means revoked, or already invalid (RFC 7009 §2.2).
        let (status, json) = self.endpoint.send(&config.0, client, &params, http).await?;
        if status.is_success() {
            return Ok(Revocation::Revoked);
        }
        let error = json
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("unknown_error");
        Err(invalid(format!("the provider refused to revoke: {error}")))
    }
}
