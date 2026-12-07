//! The MCP connect method: discover, get a client, redirect with PKCE S256,
//! `resource` and the challenged scopes; on the callback check `state` and
//! `iss` (RFC 9207) before the code goes anywhere, then redeem it.
//!
//! A server whose host the user names first (a tenant subdomain) shows a
//! one-field form before discovery.

use std::collections::BTreeMap;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use url::Url;

use super::account;
use super::client::{client_for, issuing_client};
use super::discovery::{Discovered, https};
use super::oauth::{TokenOutcome, s256, token_request};
use super::server_url::{canonical_server_url, text};
use super::{CLIENT_ID, ISSUER, McpDeps, RESOURCE, SERVER_URL};
use crate::conventions::oauth_state;
use crate::model::{
    ClientId, ConnectionConfig, Error, Field, FlowState, Grant, Input, Result, Scope, Secret, Step,
};
use crate::provider::{Advance, ConnectContext, ConnectMethod};

/// Bytes of entropy in a PKCE verifier (43 base64url characters).
const VERIFIER_BYTES: usize = 32;
/// The placeholder a tenant's subdomain fills in a server URL template.
const SUBDOMAIN: &str = "subdomain";
const MAX_LABEL_LEN: usize = 63;

/// Which server a connect flow authorizes against.
pub(crate) enum ServerOf {
    /// Known when the spec is built: a pasted URL, or a definition's
    /// `base_url` + `mcp_endpoint`.
    Fixed(Url),
    /// `template` with `{subdomain}` filled from a form the user fills
    /// first; the value is saved in the connection's config.
    Subdomain { template: String, field: Field },
}

/// What the connect method keeps between the redirect and the callback.
/// No client secret: that stays in the registry.
#[derive(Serialize, Deserialize)]
struct Pending {
    state: String,
    verifier: String,
    issuer: String,
    iss_supported: bool,
    token_endpoint: String,
    client_id: String,
    resource: String,
    redirect_uri: String,
    scopes: Vec<Scope>,
    /// Config to save with the grant: `server_url`, and a typed subdomain.
    config: BTreeMap<String, String>,
    /// The authorization server's userinfo endpoint, asked who consented
    /// when the token response has no `id_token`.
    #[serde(default)]
    userinfo_endpoint: Option<String>,
}

pub(crate) struct McpConnect {
    server: ServerOf,
    /// What to authorize, from a definition.
    asks: Asks,
    deps: McpDeps,
}

/// How a flow picks its scopes, `resource` and client.
#[derive(Clone, Debug, Default)]
pub(crate) enum Asks {
    /// A server named by URL, by the MCP spec: the 401's scopes, else the
    /// server's `scopes_supported`, plus `offline_access` when offered;
    /// `resource` as the server's metadata writes it.
    #[default]
    Spec,
    /// A catalog definition, sending exactly what Macro Connect sent, so
    /// the authorize URLs vendors saw don't change.
    Catalog(CatalogAsks),
}

/// What a catalog definition asks for (Macro Connect's rule: its
/// `scopes_to_request` and rmcp's resource).
#[derive(Clone, Debug, Default)]
pub(crate) struct CatalogAsks {
    /// The scopes asked for; when empty, `offline_access` alone if the
    /// authorization server lists it, else none.
    pub(crate) scopes: Vec<Scope>,
    /// Fixed authorize parameters (`prompt=login`).
    pub(crate) params: BTreeMap<String, String>,
    /// Register by DCR even where the authorization server also takes a
    /// metadata document (Connect's client there was a registration).
    pub(crate) prefer_registration: bool,
}

const OFFLINE_ACCESS: &str = "offline_access";

impl Asks {
    /// The scopes and `resource` to send for `server`, before the caller's
    /// own scopes.
    fn for_server(&self, server: &Url, found: &Discovered) -> (Vec<Scope>, String) {
        match self {
            Asks::Spec => (found.default_scopes(), found.resource.resource.clone()),
            Asks::Catalog(asks) => {
                let offline = Scope(OFFLINE_ACCESS.into());
                let scopes = if !asks.scopes.is_empty() {
                    asks.scopes.clone()
                } else if found.auth.scopes_supported.contains(&offline) {
                    vec![offline]
                } else {
                    Vec::new()
                };
                // The server URL as `url` serializes it (a root URL keeps
                // its slash), as Connect's rmcp sent it.
                (scopes, server.to_string())
            }
        }
    }

    fn params(&self) -> Option<&BTreeMap<String, String>> {
        match self {
            Asks::Spec => None,
            Asks::Catalog(asks) => Some(&asks.params),
        }
    }

    fn prefer_registration(&self) -> bool {
        matches!(self, Asks::Catalog(asks) if asks.prefer_registration)
    }
}

#[async_trait]
impl ConnectMethod for McpConnect {
    async fn advance(
        &self,
        ctx: &ConnectContext<'_>,
        state: FlowState,
        input: Input,
    ) -> Result<Advance> {
        match (input, &self.server) {
            (Input::Start, ServerOf::Fixed(server)) => {
                self.authorize(ctx, server, BTreeMap::new()).await
            }
            (Input::Start, ServerOf::Subdomain { field, .. }) => Ok(Advance::Show(
                Step::Form(vec![field.clone()]),
                FlowState::default(),
            )),
            (Input::Form(values), ServerOf::Subdomain { template, field }) => {
                self.typed(ctx, template, field, &values).await
            }
            (Input::Form(_), ServerOf::Fixed(_)) => {
                Err(Error::Invalid("this sign-in has no form".into()))
            }
            (Input::Callback(params), _) => self.finish(ctx, state, params).await,
        }
    }
}

impl McpConnect {
    pub(crate) fn new(server: ServerOf, asks: Asks, deps: McpDeps) -> Self {
        McpConnect { server, asks, deps }
    }

    /// The subdomain form came back: one DNS label, else the form again
    /// saying why.
    async fn typed(
        &self,
        ctx: &ConnectContext<'_>,
        template: &str,
        field: &Field,
        values: &BTreeMap<String, Secret>,
    ) -> Result<Advance> {
        let typed = values
            .get(&field.name)
            .map(|v| v.0.trim().to_ascii_lowercase())
            .unwrap_or_default();
        let server = is_dns_label(&typed)
            .then(|| canonical_server_url(&template.replace(&format!("{{{SUBDOMAIN}}}"), &typed)))
            .and_then(Result::ok);
        let Some(server) = server else {
            let mut again = field.clone();
            again.note = Some(format!(
                "{} must be one part of a host name: letters, digits and dashes.",
                field.label
            ));
            return Ok(Advance::Show(Step::Form(vec![again]), FlowState::default()));
        };
        let config = BTreeMap::from([(field.name.clone(), typed)]);
        self.authorize(ctx, &server, config).await
    }

    async fn authorize(
        &self,
        ctx: &ConnectContext<'_>,
        server: &Url,
        mut config: BTreeMap<String, String>,
    ) -> Result<Advance> {
        let found = self.deps.discovery.discover(ctx.http, server).await?;
        let client = client_for(
            self.deps.clients.as_ref(),
            ctx.http,
            ctx.callback,
            &found.auth,
            self.asks.prefer_registration(),
        )
        .await?;

        // The flow's own scopes, plus whatever the caller asks for (on a
        // step-up: what the connection had plus what the 403 named).
        let (mut scopes, resource) = self.asks.for_server(server, &found);
        for scope in ctx.scopes {
            if !scopes.contains(scope) {
                scopes.push(scope.clone());
            }
        }

        config.insert(SERVER_URL.to_owned(), text(server));
        let pending = Pending {
            state: oauth_state(ctx.session, ctx.ids),
            verifier: ctx.ids.token(VERIFIER_BYTES),
            issuer: found.auth.issuer.clone(),
            iss_supported: found.auth.iss_parameter_supported,
            token_endpoint: found.auth.token_endpoint.to_string(),
            client_id: client.id.0.clone(),
            resource,
            redirect_uri: ctx.callback.to_string(),
            scopes,
            config,
            userinfo_endpoint: found.auth.userinfo_endpoint.as_ref().map(Url::to_string),
        };

        let mut to = found.auth.authorization_endpoint.clone();
        {
            let mut q = to.query_pairs_mut();
            q.append_pair("response_type", "code")
                .append_pair("client_id", &pending.client_id)
                .append_pair("redirect_uri", &pending.redirect_uri)
                .append_pair("state", &pending.state)
                .append_pair("code_challenge", &s256(&pending.verifier))
                .append_pair("code_challenge_method", "S256")
                .append_pair("resource", &pending.resource);
            if !pending.scopes.is_empty() {
                let joined: Vec<&str> = pending.scopes.iter().map(|s| s.0.as_str()).collect();
                q.append_pair("scope", &joined.join(" "));
            }
            for (k, v) in self.asks.params().into_iter().flatten() {
                q.append_pair(k, v);
            }
        }
        let bytes = serde_json::to_vec(&pending).map_err(|_| Error::Unavailable)?;
        Ok(Advance::Show(Step::Redirect(to), FlowState(bytes)))
    }

    /// Who consented, from the authorization server's userinfo endpoint;
    /// `None` when it has none or doesn't say.
    async fn ask_userinfo(
        &self,
        ctx: &ConnectContext<'_>,
        userinfo: &Option<String>,
        issuer: &str,
        config: &BTreeMap<String, String>,
        credential: &crate::model::Credential,
    ) -> Option<account::Named> {
        let userinfo = Url::parse(userinfo.as_deref()?).ok()?;
        let issuer = Url::parse(issuer).ok()?;
        let server = Url::parse(config.get(SERVER_URL)?).ok()?;
        account::from_userinfo_endpoint(ctx.http, &userinfo, &issuer, &server, credential).await
    }

    async fn finish(
        &self,
        ctx: &ConnectContext<'_>,
        state: FlowState,
        params: BTreeMap<String, String>,
    ) -> Result<Advance> {
        let p: Pending = serde_json::from_slice(&state.0)
            .map_err(|_| Error::Invalid("this sign-in has expired; start again".into()))?;
        if params.get("state") != Some(&p.state) {
            return Err(Error::Invalid(
                "the sign-in response doesn't match this session".into(),
            ));
        }

        // RFC 9207, as the MCP spec's table says, before anything else is read.
        match params.get("iss") {
            Some(iss) if *iss != p.issuer => {
                return Err(Error::Invalid(
                    "the sign-in response came from a different authorization server".into(),
                ));
            }
            None if p.iss_supported => {
                return Err(Error::Invalid(
                    "the sign-in response is missing `iss`".into(),
                ));
            }
            _ => {}
        }
        if let Some(e) = params.get("error") {
            return Err(Error::Invalid(if e == "access_denied" {
                "you declined access".into()
            } else {
                format!("the authorization server refused: {e}")
            }));
        }
        let code = params
            .get("code")
            .ok_or_else(|| Error::Invalid("no authorization code".into()))?;

        let client_id = ClientId(p.client_id.clone());
        let client = issuing_client(self.deps.clients.as_ref(), &p.issuer, &client_id)
            .await?
            .ok_or_else(|| {
                Error::Invalid(format!(
                    "Macro's registration at {} is gone; connect again",
                    p.issuer
                ))
            })?;
        let token_endpoint = https("token_endpoint", &p.token_endpoint)?;
        let outcome = token_request(
            ctx.http,
            &token_endpoint,
            &client,
            &[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", &p.redirect_uri),
                ("code_verifier", &p.verifier),
                ("resource", &p.resource),
            ],
        )
        .await?;
        let token = match outcome {
            TokenOutcome::Issued(t) => t,
            TokenOutcome::Refused(e, d) => {
                return Err(Error::Invalid(format!(
                    "the token request was refused: {e} {d}"
                )));
            }
        };

        let scopes = token.scopes().unwrap_or(p.scopes);
        let from_id_token = token.id_token().and_then(account::from_id_token);
        let credential = token.credential(None, self.deps.clock.now());
        let named = match from_id_token {
            Some(named) => Some(named),
            None => {
                self.ask_userinfo(ctx, &p.userinfo_endpoint, &p.issuer, &p.config, &credential)
                    .await
            }
        };
        let mut config = p.config;
        config.insert(RESOURCE.to_owned(), p.resource);
        config.insert(ISSUER.to_owned(), p.issuer);
        config.insert(CLIENT_ID.to_owned(), p.client_id);
        if let Some(named) = named {
            config.insert(account::ACCOUNT_ID.to_owned(), named.id);
            config.insert(account::ACCOUNT_LABEL.to_owned(), named.label);
        }
        Ok(Advance::Done(Grant {
            credential,
            config: ConnectionConfig(config),
            scopes,
            client: Some(client_id),
        }))
    }
}

/// The field a tenant-subdomain flow asks for.
pub(crate) fn subdomain_field(label: &str, note: &str) -> Field {
    Field {
        name: SUBDOMAIN.to_owned(),
        label: label.to_owned(),
        secret: false,
        config: true,
        note: Some(note.to_owned()),
    }
}

/// One DNS label: letters, digits and inner dashes.
fn is_dns_label(s: &str) -> bool {
    let chars_ok = s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let len_ok = !s.is_empty() && s.len() <= MAX_LABEL_LEN;
    chars_ok && len_ok && !s.starts_with('-') && !s.ends_with('-')
}

#[cfg(test)]
mod test;
