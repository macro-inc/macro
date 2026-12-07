//! Hooks: code for providers that break a standard. A definition names them
//! under `hooks`, by part (`classify: slack_ok_false`). Each replaces exactly
//! one part, gets the standard part to wrap, and declares what the check must
//! verify for it (the provider secrets it reads, the config it saves).
//!
//! Two keys only adjust a standard part instead of replacing it:
//! `token_request` (how the code exchange and the refresher write their token
//! requests) and the `connect` hooks in [`Hooks::scope_join`].

use std::collections::BTreeMap;

use async_trait::async_trait;
use bytes::Bytes;
use http::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use serde_json::{Value, json};

use super::call::sensitive;
use super::call::{StandardClassify, retry_after};
use super::connect::ScopeJoin;
use super::identify::PointerIdentify;
use super::invalid;
use super::oauth::{TokenStyle, basic_header, issuing};
use super::template::{UrlTemplate, ValueKind};
use crate::model::{
    ClientSet, ConnectionConfig, Credential, Error, ProviderSecrets, Result, Scope,
};
use crate::ports::outbound::Transport;
use crate::provider::{
    Classify, ConnectMethod, Endpoints, Identify, Refresher, Revocation, Revoker, Signer, Verdict,
};
use crate::provider_def::{ConnectDef, ProviderDef};

/// What a hook gets: the (resolved) definition, the provider's secrets, and
/// the part it replaces, when the definition has a standard one, so it can
/// wrap it.
pub(crate) struct HookInput<'a, T: ?Sized> {
    pub(crate) def: &'a ProviderDef,
    pub(crate) secrets: &'a ProviderSecrets,
    pub(crate) standard: Option<Box<T>>,
}

type Make<T> = Box<dyn Fn(HookInput<'_, T>) -> std::result::Result<Box<T>, String> + Send + Sync>;

/// Code that replaces one part, with what the check must verify for it.
pub(crate) struct Hook<T: ?Sized> {
    /// `ProviderSecrets::keys` entries it reads.
    pub(crate) keys: Vec<String>,
    /// Whether it needs the provider's OAuth clients.
    pub(crate) clients: bool,
    /// Config keys it saves while connecting (connect hooks), so base URLs
    /// may use them.
    pub(crate) provides: Vec<String>,
    make: Make<T>,
}

impl<T: ?Sized> Hook<T> {
    pub(crate) fn new(
        make: impl Fn(HookInput<'_, T>) -> std::result::Result<Box<T>, String> + Send + Sync + 'static,
    ) -> Self {
        Hook {
            keys: vec![],
            clients: false,
            provides: vec![],
            make: Box::new(make),
        }
    }

    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "no built-in hook reads a provider key yet")
    )]
    pub(crate) fn needs_keys(mut self, keys: &[&str]) -> Self {
        self.keys = keys.iter().map(|s| (*s).to_owned()).collect();
        self
    }

    pub(crate) fn needs_clients(mut self) -> Self {
        self.clients = true;
        self
    }

    pub(crate) fn provides(mut self, keys: &[&str]) -> Self {
        self.provides = keys.iter().map(|s| (*s).to_owned()).collect();
        self
    }

    pub(crate) fn make(&self, input: HookInput<'_, T>) -> std::result::Result<Box<T>, String> {
        (self.make)(input)
    }
}

/// What the check needs to know about a named hook.
pub(crate) struct HookMeta<'a> {
    pub(crate) keys: &'a [String],
    pub(crate) clients: bool,
    pub(crate) provides: &'a [String],
}

/// Every hook, by part and name.
#[derive(Default)]
pub(crate) struct Hooks {
    pub(crate) token_request: BTreeMap<String, TokenStyle>,
    pub(crate) scope_join: BTreeMap<String, ScopeJoin>,
    pub(crate) connect: BTreeMap<String, Hook<dyn ConnectMethod>>,
    pub(crate) identify: BTreeMap<String, Hook<dyn Identify>>,
    pub(crate) endpoints: BTreeMap<String, Hook<dyn Endpoints>>,
    pub(crate) signer: BTreeMap<String, Hook<dyn Signer>>,
    pub(crate) classify: BTreeMap<String, Hook<dyn Classify>>,
    pub(crate) refresher: BTreeMap<String, Hook<dyn Refresher>>,
    pub(crate) revoker: BTreeMap<String, Hook<dyn Revoker>>,
}

/// The keys a definition's `hooks` may use.
pub(crate) const PARTS: [&str; 8] = [
    "token_request",
    "connect",
    "identify",
    "endpoints",
    "signer",
    "classify",
    "refresher",
    "revoker",
];

const NO_META: HookMeta<'static> = HookMeta {
    keys: &[],
    clients: false,
    provides: &[],
};

fn meta<'a, T: ?Sized>(r: &'a BTreeMap<String, Hook<T>>, name: &str) -> Option<HookMeta<'a>> {
    r.get(name).map(|h| HookMeta {
        keys: &h.keys,
        clients: h.clients,
        provides: &h.provides,
    })
}

impl Hooks {
    /// What the named hook needs, if `part` has a hook by that name.
    pub(crate) fn meta(&self, part: &str, name: &str) -> Option<HookMeta<'_>> {
        match part {
            "token_request" => self.token_request.get(name).map(|_| NO_META),
            "connect" => self
                .scope_join
                .get(name)
                .map(|_| NO_META)
                .or_else(|| meta(&self.connect, name)),
            "identify" => meta(&self.identify, name),
            "endpoints" => meta(&self.endpoints, name),
            "signer" => meta(&self.signer, name),
            "classify" => meta(&self.classify, name),
            "refresher" => meta(&self.refresher, name),
            "revoker" => meta(&self.revoker, name),
            _ => None,
        }
    }

    /// The hooks that ship with the service.
    pub(crate) fn builtin() -> Hooks {
        let mut h = Hooks::default();
        h.token_request
            .insert("json_basic_token".into(), TokenStyle::JsonBasic);
        h.token_request
            .insert("json_post_token".into(), TokenStyle::JsonPost);
        h.scope_join.insert("comma_scopes".into(), ScopeJoin::Comma);
        // MCP builds an `mcp_oauth` provider's connect (crate::mcp); the
        // catalog only needs to know it exists and what it saves.
        h.connect.insert(
            "zendesk_subdomain".into(),
            Hook::new(|i: HookInput<'_, dyn ConnectMethod>| {
                i.standard
                    .ok_or_else(|| "only for mcp_oauth providers, which MCP builds".to_owned())
            })
            .provides(&["subdomain"]),
        );
        h.connect.insert(
            "mcp_dcr".into(),
            Hook::new(|i: HookInput<'_, dyn ConnectMethod>| {
                i.standard
                    .ok_or_else(|| "only for mcp_oauth providers, which MCP builds".to_owned())
            }),
        );
        h.classify.insert(
            "slack_ok_false".into(),
            Hook::new(|i: HookInput<'_, dyn Classify>| {
                let standard = i.standard.unwrap_or_else(|| Box::new(StandardClassify));
                Ok(Box::new(SlackOkFalse { standard }) as Box<dyn Classify>)
            }),
        );
        h.classify.insert(
            "google_rate_limit".into(),
            Hook::new(|i: HookInput<'_, dyn Classify>| {
                let standard = i.standard.unwrap_or_else(|| Box::new(StandardClassify));
                Ok(Box::new(GoogleRateLimit { standard }) as Box<dyn Classify>)
            }),
        );
        h.identify.insert(
            "linear_viewer".into(),
            Hook::new(|_: HookInput<'_, dyn Identify>| {
                Ok(Box::new(PointerIdentify {
                    method: http::Method::POST,
                    path: http::uri::PathAndQuery::from_static("/graphql"),
                    body: Some(Bytes::from(
                        json!({ "query": "{ viewer { id email } }" }).to_string(),
                    )),
                    account_id: "/data/viewer/id".into(),
                    label: "/data/viewer/email".into(),
                    config: vec![],
                }) as Box<dyn Identify>)
            }),
        );
        h.revoker.insert(
            "revoke_never".into(),
            Hook::new(
                |_: HookInput<'_, dyn Revoker>| Ok(Box::new(RevokeNever) as Box<dyn Revoker>),
            ),
        );
        h.revoker.insert(
            "bearer_revoke".into(),
            Hook::new(|i: HookInput<'_, dyn Revoker>| {
                Ok(Box::new(BearerRevoke {
                    url: revoke_url(i.def)?,
                    method: http::Method::POST,
                }) as Box<dyn Revoker>)
            }),
        );
        h.revoker.insert(
            "meta_revoke".into(),
            Hook::new(|i: HookInput<'_, dyn Revoker>| {
                Ok(Box::new(BearerRevoke {
                    url: revoke_url(i.def)?,
                    method: http::Method::DELETE,
                }) as Box<dyn Revoker>)
            }),
        );
        h.revoker.insert(
            "json_basic_revoke".into(),
            Hook::new(|i: HookInput<'_, dyn Revoker>| {
                Ok(Box::new(JsonBasicRevoke {
                    url: revoke_url(i.def)?,
                    clients: clients(i.secrets)?,
                }) as Box<dyn Revoker>)
            })
            .needs_clients(),
        );
        h.revoker.insert(
            "github_revoke".into(),
            Hook::new(|i: HookInput<'_, dyn Revoker>| {
                Ok(Box::new(GithubRevoke {
                    clients: clients(i.secrets)?,
                }) as Box<dyn Revoker>)
            })
            .needs_clients(),
        );
        h
    }
}

fn clients(secrets: &ProviderSecrets) -> std::result::Result<ClientSet, String> {
    secrets
        .clients
        .clone()
        .ok_or_else(|| "needs the provider's OAuth clients".to_owned())
}

/// The definition's `connect.revoke_url`, which a revoker hook sends to.
/// No placeholders: a revoker hook gets no flow values.
fn revoke_url(def: &ProviderDef) -> std::result::Result<UrlTemplate, String> {
    let Some(ConnectDef::Oauth2Code {
        revoke_url: Some(url),
        ..
    }) = &def.connect
    else {
        return Err("needs connect.revoke_url".to_owned());
    };
    let t = UrlTemplate::parse(url)?;
    if t.vars().next().is_some() {
        return Err("connect.revoke_url may have no placeholders for this revoker".to_owned());
    }
    Ok(t)
}

/// The access token a revoker sends.
fn access_of(c: &Credential) -> Option<&str> {
    match c {
        Credential::Token { access, .. } => Some(&access.0),
        _ => None,
    }
}

/// Sends a revocation; any 2xx is done, 5xx and 429 retry later.
async fn send_revoke(http: &dyn Transport, req: http::Request<Bytes>) -> Result<Revocation> {
    let res = http.send(req).await?;
    let status = res.status();
    if status.is_success() {
        Ok(Revocation::Revoked)
    } else if status.is_server_error() || status == http::StatusCode::TOO_MANY_REQUESTS {
        Err(Error::Unavailable)
    } else {
        Err(invalid(format!(
            "the provider refused to revoke (HTTP {})",
            status.as_u16()
        )))
    }
}

// =====================================================================
// Classify hooks
// =====================================================================

/// JSON error bodies are small; this much is enough to read one.
const ERROR_BODY_PEEK: usize = 4 * 1024;

fn is_json(head: &http::response::Parts) -> bool {
    head.headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/json"))
}

/// Slack answers HTTP 200 with `{"ok": false, "error": "invalid_auth"}`. Reads
/// that, after the standard classifier has had its say on the status code.
pub(crate) struct SlackOkFalse {
    pub(crate) standard: Box<dyn Classify>,
}

impl Classify for SlackOkFalse {
    fn peek(&self, head: &http::response::Parts) -> usize {
        if is_json(head) { ERROR_BODY_PEEK } else { 0 }
    }

    fn classify(&self, head: &http::response::Parts, body: &[u8]) -> Verdict {
        let verdict = self.standard.classify(head, body);
        if verdict != Verdict::Fine {
            return verdict;
        }
        let Ok(json) = serde_json::from_slice::<Value>(body) else {
            return Verdict::Fine;
        };
        if json.get("ok") != Some(&Value::Bool(false)) {
            return Verdict::Fine;
        }
        match json
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or_default()
        {
            "token_expired" => Verdict::Expired,
            "invalid_auth" | "not_authed" | "token_revoked" | "account_inactive" => {
                Verdict::Revoked
            }
            "missing_scope" => {
                let needed = json
                    .get("needed")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                Verdict::MissingScope(
                    needed
                        .split(',')
                        .filter(|s| !s.is_empty())
                        .map(|s| Scope(s.into()))
                        .collect(),
                )
            }
            "ratelimited" => Verdict::RateLimited {
                retry_after_secs: retry_after(&head.headers),
            },
            // Anything else (`channel_not_found`) is Slack's answer to the call.
            _ => Verdict::Fine,
        }
    }
}

/// Google answers a rate limit with 403 and `rateLimitExceeded` (or
/// `userRateLimitExceeded`) in the body; that is a rate limit, not a
/// permission.
pub(crate) struct GoogleRateLimit {
    pub(crate) standard: Box<dyn Classify>,
}

const GOOGLE_RATE_LIMIT_REASONS: [&str; 2] = ["rateLimitExceeded", "userRateLimitExceeded"];

impl Classify for GoogleRateLimit {
    fn peek(&self, head: &http::response::Parts) -> usize {
        let inner = self.standard.peek(head);
        if head.status == http::StatusCode::FORBIDDEN && is_json(head) {
            inner.max(ERROR_BODY_PEEK)
        } else {
            inner
        }
    }

    fn classify(&self, head: &http::response::Parts, body: &[u8]) -> Verdict {
        if head.status == http::StatusCode::FORBIDDEN
            && let Ok(json) = serde_json::from_slice::<Value>(body)
        {
            let limited = json
                .pointer("/error/errors")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|e| e.get("reason").and_then(Value::as_str))
                .any(|r| GOOGLE_RATE_LIMIT_REASONS.contains(&r));
            if limited {
                return Verdict::RateLimited {
                    retry_after_secs: retry_after(&head.headers),
                };
            }
        }
        self.standard.classify(head, body)
    }
}

// =====================================================================
// Revoker hooks
// =====================================================================

/// Never revokes upstream: the grant is shared (Macro's own sign-in, another
/// deployment, another connection of the same vendor user), so ending it
/// would break the others. Disconnecting only deletes the credential.
pub(crate) struct RevokeNever;

#[async_trait]
impl Revoker for RevokeNever {
    async fn revoke(
        &self,
        _: &Credential,
        _: &ConnectionConfig,
        _: &dyn Transport,
    ) -> Result<Revocation> {
        Ok(Revocation::NotRevocable)
    }
}

/// The access token as a Bearer header, no body, no client authentication
/// (Dropbox and Linear `POST`, Meta `DELETE`).
pub(crate) struct BearerRevoke {
    pub(crate) url: UrlTemplate,
    pub(crate) method: http::Method,
}

#[async_trait]
impl Revoker for BearerRevoke {
    async fn revoke(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        http: &dyn Transport,
    ) -> Result<Revocation> {
        let Some(access) = access_of(c) else {
            return Ok(Revocation::NotRevocable);
        };
        let req = http::Request::builder()
            .method(self.method.clone())
            .uri(self.url.fill(&config.0)?.as_str())
            .header(AUTHORIZATION, sensitive(&format!("Bearer {access}"))?)
            .body(Bytes::new())
            .map_err(|_| Error::Unavailable)?;
        send_revoke(http, req).await
    }
}

/// `{"token": <access token>}` as JSON, HTTP Basic as the issuing client
/// (Notion).
pub(crate) struct JsonBasicRevoke {
    pub(crate) url: UrlTemplate,
    pub(crate) clients: ClientSet,
}

#[async_trait]
impl Revoker for JsonBasicRevoke {
    async fn revoke(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        http: &dyn Transport,
    ) -> Result<Revocation> {
        let Some(access) = access_of(c) else {
            return Ok(Revocation::NotRevocable);
        };
        let client = issuing(&self.clients, config)?;
        let secret = client.secret.as_ref().ok_or(Error::Unavailable)?;
        let req = http::Request::post(self.url.fill(&config.0)?.as_str())
            .header(
                AUTHORIZATION,
                sensitive(&basic_header(&client.id.0, &secret.0, false))?,
            )
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "application/json")
            .body(Bytes::from(json!({ "token": access }).to_string()))
            .map_err(|_| Error::Unavailable)?;
        send_revoke(http, req).await
    }
}

/// GitHub's grant deletion for an OAuth app: `DELETE
/// /applications/{client_id}/token` with `{"access_token": ...}`, HTTP Basic
/// as the issuing client.
pub(crate) struct GithubRevoke {
    pub(crate) clients: ClientSet,
}

const GITHUB_API: &str = "https://api.github.com";

#[async_trait]
impl Revoker for GithubRevoke {
    async fn revoke(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        http: &dyn Transport,
    ) -> Result<Revocation> {
        let Some(access) = access_of(c) else {
            return Ok(Revocation::NotRevocable);
        };
        let client = issuing(&self.clients, config)?;
        let secret = client.secret.as_ref().ok_or(Error::Unavailable)?;
        ValueKind::Segment
            .checked("client_id", &client.id.0)
            .map_err(|_| Error::Unavailable)?;
        let req = http::Request::delete(format!("{GITHUB_API}/applications/{}/token", client.id.0))
            .header(
                AUTHORIZATION,
                sensitive(&basic_header(&client.id.0, &secret.0, false))?,
            )
            .header(ACCEPT, "application/vnd.github+json")
            .header(CONTENT_TYPE, "application/json")
            .header(http::header::USER_AGENT, "macro-connector")
            .body(Bytes::from(json!({ "access_token": access }).to_string()))
            .map_err(|_| Error::Unavailable)?;
        send_revoke(http, req).await
    }
}
