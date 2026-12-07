//! The OAuth authorization server every OAuth vendor (and every MCP
//! authorization server) plays: the consent page, the token endpoint (codes,
//! refresh tokens, client credentials), RFC 7009 revocation, and client
//! authentication.

use std::collections::BTreeMap;
use std::sync::Arc;

use bytes::Bytes;
use connector_core::model::ClientAuth;
use http::Response;
use serde_json::{Value, json};
use url::Url;

use super::profile::{DeadStyle, Kind, Mcp};
use super::state::{Client, Code, GrantKind, State};
use super::template::{Vars, set_pointer};
use super::{Consent, Refusal, Seen, wire};

/// What differs between the authorization servers the vendor plays.
pub(super) struct Rules {
    pub(super) pkce: bool,
    /// MCP: the resource every authorize, token and refresh request must name.
    pub(super) resource: Option<String>,
    /// MCP, one server per account: authorize must name the consenting
    /// account's server as `resource`, and token and refresh requests the
    /// same one the code or grant was issued for.
    pub(super) per_account: Option<Mcp>,
    /// MCP: the issuer sent back as `iss` on the callback (RFC 9207).
    pub(super) issuer: Option<String>,
    /// Errors as HTTP 200 `{"ok": false}`, Slack's way.
    pub(super) slack: bool,
    /// Parameters the authorize URL must carry exactly.
    pub(super) params: Vec<(String, String)>,
    /// MCP: scopes the authorize URL's `scope` must include (a catalog
    /// definition's `scopes`).
    pub(super) scopes: Vec<String>,
    pub(super) token_path: Vec<String>,
    pub(super) token_config: Vec<(String, String)>,
    /// Whether refresh tokens are issued.
    pub(super) refresh: bool,
    pub(super) ttl: Option<u64>,
}

/// How a request's client authenticated, before checking it.
pub(super) enum Presented {
    Basic(String, String),
    Post(String, String),
    /// `client_id` in the body, no secret.
    Public(String),
    Nothing,
}

/// An OAuth error, to answer as the vendor answers errors.
pub(super) struct OAuthError {
    status: u16,
    code: &'static str,
    description: String,
}

pub(super) fn error(status: u16, code: &'static str, description: impl Into<String>) -> OAuthError {
    OAuthError {
        status,
        code,
        description: description.into(),
    }
}

fn invalid_grant(description: impl Into<String>) -> OAuthError {
    error(400, "invalid_grant", description)
}

fn invalid_client(description: impl Into<String>) -> OAuthError {
    error(401, "invalid_client", description)
}

impl OAuthError {
    pub(super) fn answer(&self, slack: bool) -> Response<Bytes> {
        if slack {
            return wire::json(200, &json!({ "ok": false, "error": self.code }));
        }
        let headers: Vec<(&str, String)> = if self.status == 401 {
            vec![("www-authenticate", r#"Basic realm="token""#.to_owned())]
        } else {
            Vec::new()
        };
        wire::json_with(
            self.status,
            &headers,
            &json!({ "error": self.code, "error_description": self.description }),
        )
    }
}

/// How the client in `seen` (with form `form`) presented itself.
pub(super) fn presented(
    seen: &Seen,
    form: &BTreeMap<String, String>,
) -> Result<Presented, OAuthError> {
    let id = form.get("client_id");
    match (wire::basic_client(seen), form.get("client_secret")) {
        (Some(_), Some(_)) => Err(invalid_client(
            "the client authenticated two ways (Basic and the body)",
        )),
        (Some((basic_id, _)), None) if id.is_some_and(|i| *i != basic_id) => Err(invalid_client(
            "client_id in the body differs from the Basic header",
        )),
        (Some((basic_id, secret)), None) => Ok(Presented::Basic(basic_id, secret)),
        (None, Some(secret)) => match id {
            Some(id) => Ok(Presented::Post(id.clone(), secret.clone())),
            None => Err(error(
                400,
                "invalid_request",
                "client_secret without client_id",
            )),
        },
        (None, None) => Ok(id.map_or(Presented::Nothing, |id| Presented::Public(id.clone()))),
    }
}

/// The form body of a token-style request: form-encoded, no repeats.
pub(super) fn form_body(seen: &Seen) -> Result<BTreeMap<String, String>, OAuthError> {
    if !wire::content_type_is(seen, wire::FORM) {
        return Err(error(
            400,
            "invalid_request",
            "the body must be application/x-www-form-urlencoded",
        ));
    }
    wire::pairs(&seen.body).map_err(|e| error(400, "invalid_request", e))
}

/// A JSON body of string fields, as Notion's and Atlassian's token
/// endpoints take (hooks `json_basic_token`, `json_post_token`).
pub(super) fn json_body(seen: &Seen) -> Result<BTreeMap<String, String>, OAuthError> {
    if !wire::content_type_is(seen, wire::JSON) {
        return Err(error(
            400,
            "invalid_request",
            "the body must be application/json",
        ));
    }
    let Ok(Value::Object(fields)) = serde_json::from_slice::<Value>(&seen.body) else {
        return Err(error(
            400,
            "invalid_request",
            "the body is not a JSON object",
        ));
    };
    fields
        .into_iter()
        .map(|(k, v)| match v {
            Value::String(s) => Ok((k, s)),
            _ => Err(error(
                400,
                "invalid_request",
                format!("`{k}` is not a string"),
            )),
        })
        .collect()
}

/// A token request's fields: JSON where the vendor takes JSON, else a form.
fn token_body(seen: &Seen, json: bool) -> Result<BTreeMap<String, String>, OAuthError> {
    if json {
        json_body(seen)
    } else {
        form_body(seen)
    }
}

impl State {
    /// Whether vendor `v`'s token endpoint takes JSON bodies.
    fn json_token(&self, v: usize) -> bool {
        matches!(&self.vendors[v].profile.kind, Kind::OAuth(o) if o.json_token)
    }

    pub(super) fn rules(&self, v: usize) -> Rules {
        let profile = &self.vendors[v].profile;
        let mut rules = Rules {
            pkce: profile.pkce,
            resource: None,
            per_account: None,
            issuer: None,
            slack: profile.dead == DeadStyle::SlackOkFalse,
            params: Vec::new(),
            scopes: Vec::new(),
            token_path: Vec::new(),
            token_config: Vec::new(),
            refresh: profile.refresh.is_some(),
            ttl: profile.ttl,
        };
        match &profile.kind {
            Kind::OAuth(o) => {
                rules.params.clone_from(&o.params);
                rules.token_path.clone_from(&o.token_path);
                rules.token_config.clone_from(&o.token_config);
            }
            Kind::Mcp(m) => {
                rules.pkce = true;
                if m.per_account() {
                    rules.per_account = Some(m.clone());
                } else {
                    rules.resource = m.fixed_server().map(|s| m.resource_of(&s));
                }
                rules.issuer = Some(m.issuer.clone());
                rules.params.clone_from(&m.params);
                rules.scopes.clone_from(&m.required_scopes);
            }
            Kind::App(_) | Kind::Form(_) | Kind::Site => {}
        }
        rules
    }

    /// Checks a presented client against vendor `v`'s registrations.
    pub(super) fn authenticate(&self, v: usize, p: &Presented) -> Result<Client, OAuthError> {
        let id = match p {
            Presented::Basic(id, _) | Presented::Post(id, _) | Presented::Public(id) => id,
            Presented::Nothing => return Err(invalid_client("no client authentication")),
        };
        let client = self
            .client(v, id)
            .ok_or_else(|| invalid_client("unknown client"))?;
        match (client.auth, p) {
            (ClientAuth::Basic, Presented::Basic(_, s))
            | (ClientAuth::Post, Presented::Post(_, s))
                if client.secret.as_ref() == Some(s) =>
            {
                Ok(client)
            }
            (ClientAuth::Basic, Presented::Basic(..)) | (ClientAuth::Post, Presented::Post(..)) => {
                Err(invalid_client("wrong client secret"))
            }
            (ClientAuth::None, Presented::Public(_)) => Ok(client),
            (expected, _) => Err(invalid_client(format!(
                "this client must authenticate with {expected:?}"
            ))),
        }
    }

    /// The consent page at an authorize URL: the strict checks, then the
    /// user's choice.
    pub(super) fn authorize(
        &mut self,
        v: usize,
        url: &Url,
        scope: &Vars,
        consent: &Consent,
        rules: &Rules,
    ) -> Result<Url, Refusal> {
        let q = wire::query(url).map_err(Refusal::BadRequest)?;
        if q.get("response_type").map(String::as_str) != Some("code") {
            return Err(Refusal::BadRequest("response_type must be code".into()));
        }
        let client_id = q.get("client_id").ok_or(Refusal::UnknownClient)?;
        let client = self.client(v, client_id).ok_or(Refusal::UnknownClient)?;
        let redirect = q.get("redirect_uri").ok_or(Refusal::RedirectUriMismatch)?;
        if !client.redirect_uris.contains(redirect) {
            return Err(Refusal::RedirectUriMismatch);
        }
        let state = q
            .get("state")
            .filter(|s| !s.is_empty())
            .ok_or(Refusal::MissingState)?;
        let challenge = match (
            q.get("code_challenge"),
            q.get("code_challenge_method").map(String::as_str),
        ) {
            (Some(c), Some("S256")) if wire::pkce_shaped(c) => Some(c.clone()),
            (None, None) if !rules.pkce && client.auth != ClientAuth::None => None,
            _ => return Err(Refusal::PkceRequired),
        };
        for (k, want) in &rules.params {
            if q.get(k) != Some(want) {
                return Err(Refusal::BadRequest(format!("`{k}` must be `{want}`")));
            }
        }
        let asked: Vec<&str> = q
            .get("scope")
            .map(|s| s.split(' ').collect())
            .unwrap_or_default();
        if let Some(missing) = rules.scopes.iter().find(|s| !asked.contains(&s.as_str())) {
            return Err(Refusal::BadRequest(format!(
                "`scope` must include `{missing}`"
            )));
        }
        let back = |pairs: &[(&str, &str)]| -> Result<Url, Refusal> {
            let mut u = Url::parse(redirect).map_err(|e| Refusal::BadRequest(e.to_string()))?;
            {
                let mut qp = u.query_pairs_mut();
                qp.extend_pairs(pairs);
                qp.append_pair("state", state);
                if let Some(iss) = &rules.issuer {
                    qp.append_pair("iss", iss);
                }
            }
            Ok(u)
        };
        if let Some(resource) = &rules.resource
            && q.get("resource") != Some(resource)
        {
            return back(&[("error", "invalid_target")]);
        }
        let mut resource = rules.resource.clone();
        let mut server_vars = None;
        if let Some(m) = &rules.per_account {
            let named = q.get("resource");
            let Some(vars) = named.and_then(|r| m.server_of_resource(r)) else {
                return back(&[("error", "invalid_target")]);
            };
            resource = named.cloned();
            server_vars = Some(vars);
        }
        let Some(account) = consent.account() else {
            return back(&[("error", "access_denied")]);
        };
        let a = self
            .account_named(v, account)
            .ok_or(Refusal::UnknownAccount)?;
        if let Some(vars) = &server_vars
            && self.account_for(v, vars) != Some(a)
        {
            return Err(Refusal::UnknownAccount);
        }
        if !scope.is_empty() && self.account_for(v, scope) != Some(a) {
            return Err(Refusal::UnknownAccount);
        }
        let scopes = match consent {
            Consent::ApproveScopes { scopes, .. } => scopes.clone(),
            _ => q
                .get("scope")
                .map(|s| s.split_whitespace().map(str::to_owned).collect())
                .unwrap_or_default(),
        };
        let code = Code {
            vendor: v,
            account: a,
            client: client.id,
            redirect_uri: Some(redirect.clone()),
            challenge,
            scopes,
            resource,
            expires_at: self.code_expiry(),
            used: false,
            grant: None,
            kind: GrantKind::OAuth,
        };
        let code = self.issue_code(code);
        self.vendors[v].stats.authorizations += 1;
        back(&[("code", &code)])
    }

    /// POST to an OAuth token endpoint.
    pub(super) fn token_endpoint(
        &mut self,
        v: usize,
        seen: &Seen,
        scope: &Vars,
        rules: &Rules,
    ) -> Response<Bytes> {
        let res = token_body(seen, self.json_token(v)).and_then(|form| {
            let client = self.authenticate(v, &presented(seen, &form)?)?;
            match form.get("grant_type").map(String::as_str) {
                Some("authorization_code") => self.exchange_code(v, &form, &client, scope, rules),
                Some("refresh_token") => self.refresh_grant(v, &form, &client, rules),
                Some(_) => Err(error(
                    400,
                    "unsupported_grant_type",
                    "unsupported grant_type",
                )),
                None => Err(error(400, "invalid_request", "no grant_type")),
            }
        });
        res.unwrap_or_else(|e| e.answer(rules.slack))
    }

    fn exchange_code(
        &mut self,
        v: usize,
        form: &BTreeMap<String, String>,
        client: &Client,
        scope: &Vars,
        rules: &Rules,
    ) -> Result<Response<Bytes>, OAuthError> {
        let value = form
            .get("code")
            .ok_or_else(|| error(400, "invalid_request", "no code"))?;
        let code = self
            .codes
            .get(value)
            .filter(|c| c.vendor == v && c.kind == GrantKind::OAuth)
            .cloned()
            .ok_or_else(|| invalid_grant("unknown code"))?;
        if code.used {
            // A replayed code ends the grant it made (RFC 6749 §4.1.2).
            if let Some(g) = code.grant {
                self.grants[g].live = false;
            }
            return Err(invalid_grant("the code was already used"));
        }
        if let Some(c) = self.codes.get_mut(value) {
            c.used = true;
        }
        if code.expires_at <= self.now() {
            return Err(invalid_grant("the code expired"));
        }
        if code.client != client.id {
            return Err(invalid_grant("the code was issued to another client"));
        }
        if let Some(r) = &code.redirect_uri
            && form.get("redirect_uri") != Some(r)
        {
            return Err(invalid_grant(
                "redirect_uri differs from the authorize request",
            ));
        }
        if let Some(challenge) = &code.challenge {
            match form.get("code_verifier") {
                Some(verifier) if wire::s256(verifier) == *challenge => {}
                Some(_) => return Err(invalid_grant("the code verifier doesn't match")),
                None => return Err(invalid_grant("code_verifier is required")),
            }
        }
        let resource_ok = match (&rules.resource, &rules.per_account) {
            (Some(r), _) => form.get("resource") == Some(r) && code.resource.as_ref() == Some(r),
            (None, Some(_)) => {
                code.resource.is_some() && form.get("resource") == code.resource.as_ref()
            }
            (None, None) => true,
        };
        if !resource_ok {
            return Err(error(
                400,
                "invalid_target",
                "resource must name this server",
            ));
        }
        if !scope.is_empty() && self.account_for(v, scope) != Some(code.account) {
            return Err(invalid_grant("the code belongs to another shop"));
        }
        let g = self.new_grant(
            v,
            code.account,
            GrantKind::OAuth,
            Some(client.id.clone()),
            code.scopes.clone(),
            code.resource.clone(),
        );
        if let Some(c) = self.codes.get_mut(value) {
            c.grant = Some(g);
        }
        let access = self.issue_access(g, rules.ttl);
        let refresh = rules.refresh.then(|| self.issue_refresh(g));
        self.vendors[v].stats.code_exchanges += 1;
        let body = self.token_body(v, g, rules, &access, refresh.as_deref());
        Ok(wire::json(200, &body))
    }

    fn refresh_grant(
        &mut self,
        v: usize,
        form: &BTreeMap<String, String>,
        client: &Client,
        rules: &Rules,
    ) -> Result<Response<Bytes>, OAuthError> {
        let token = form
            .get("refresh_token")
            .ok_or_else(|| error(400, "invalid_request", "no refresh_token"))?;
        let checked = self.check_refresh(v, token, client, form, rules);
        let g = checked.inspect_err(|_| self.vendors[v].stats.refused_refreshes += 1)?;
        let rotate = self.vendors[v].rotating;
        if rotate && let Some(r) = self.refresh_tokens.get_mut(token) {
            r.spent = true;
        }
        let access = self.issue_access(g, rules.ttl);
        let fresh = rotate.then(|| self.issue_refresh(g));
        self.vendors[v].stats.refreshes += 1;
        let body = self.token_body(v, g, rules, &access, fresh.as_deref());
        Ok(wire::json(200, &body))
    }

    fn check_refresh(
        &self,
        v: usize,
        token: &str,
        client: &Client,
        form: &BTreeMap<String, String>,
        rules: &Rules,
    ) -> Result<usize, OAuthError> {
        let r = self
            .refresh_tokens
            .get(token)
            .filter(|r| self.grants[r.grant].vendor == v)
            .ok_or_else(|| invalid_grant("unknown refresh token"))?;
        let grant = &self.grants[r.grant];
        if r.spent {
            return Err(invalid_grant("the refresh token was already used"));
        }
        if !grant.live {
            return Err(invalid_grant("the grant was revoked"));
        }
        if grant.client.as_deref() != Some(client.id.as_str()) {
            return Err(invalid_grant(
                "the refresh token was issued to another client",
            ));
        }
        let resource_ok = match (&rules.resource, &rules.per_account) {
            (Some(r), _) => form.get("resource") == Some(r) && grant.resource.as_ref() == Some(r),
            (None, Some(_)) => {
                grant.resource.is_some() && form.get("resource") == grant.resource.as_ref()
            }
            (None, None) => true,
        };
        if !resource_ok {
            return Err(error(
                400,
                "invalid_target",
                "resource must name this server",
            ));
        }
        Ok(r.grant)
    }

    /// The token response: `access_token` (or wherever `token_path` says),
    /// `refresh_token`, `expires_in`, `scope`, plus `token_config` values.
    fn token_body(
        &self,
        v: usize,
        g: usize,
        rules: &Rules,
        access: &str,
        refresh: Option<&str>,
    ) -> Value {
        let (field, parents) = match rules.token_path.split_last() {
            Some((last, parents)) => (last.as_str(), parents),
            None => ("access_token", &[][..]),
        };
        let mut holder = json!({ "token_type": "bearer" });
        holder[field] = json!(access);
        if let Some(ttl) = rules.ttl {
            holder["expires_in"] = json!(ttl);
        }
        if let Some(r) = refresh {
            holder["refresh_token"] = json!(r);
        }
        holder["scope"] = json!(self.grants[g].scopes.join(" "));
        if let Kind::Mcp(m) = &self.vendors[v].profile.kind
            && m.id_token
        {
            let spec = &self.vendors[v].accounts[self.grants[g].account].spec;
            holder["id_token"] = json!(unsigned_jwt(&json!({
                "iss": m.issuer,
                "sub": spec.id,
                "email": spec.label,
            })));
        }
        let mut body = if parents.is_empty() {
            holder
        } else {
            let mut root = json!({});
            set_pointer(&mut root, &format!("/{}", parents.join("/")), holder);
            root
        };
        if rules.slack {
            body["ok"] = json!(true);
        }
        let account = &self.vendors[v].accounts[self.grants[g].account];
        for (key, pointer) in &rules.token_config {
            if let Some(value) = account.config.get(key) {
                set_pointer(&mut body, pointer, json!(value));
            }
        }
        body
    }

    /// RFC 7009 revocation (also Slack's `auth.revoke`): the token in the
    /// form's `token` or a Bearer header; client authentication optional but
    /// checked when present. Answers 200 whether or not the token was live.
    pub(super) fn revoke_endpoint(
        &mut self,
        v: usize,
        seen: &Seen,
        rules: &Rules,
    ) -> Response<Bytes> {
        let res = (|| {
            if self.vendors[v].refuse_revocations {
                return Err(error(401, "invalid_client", "client authentication failed"));
            }
            // A form (RFC 7009), a JSON object (Notion's `token`, GitHub's
            // `access_token`), or nothing but a Bearer header.
            let form = if seen.body.is_empty() {
                BTreeMap::new()
            } else if wire::content_type_is(seen, wire::JSON) {
                json_body(seen)?
            } else {
                form_body(seen)?
            };
            let p = presented(seen, &form)?;
            if matches!(p, Presented::Basic(..) | Presented::Post(..)) {
                self.authenticate(v, &p)?;
            }
            let token = form
                .get("token")
                .or_else(|| form.get("access_token"))
                .cloned()
                .or_else(|| wire::bearer(seen).map(str::to_owned))
                .ok_or_else(|| error(400, "invalid_request", "no token"))?;
            if let Some(g) = self.any_token_grant(v, &token)
                && self.grants[g].live
            {
                self.grants[g].live = false;
                self.vendors[v].stats.revocations += 1;
            }
            Ok(wire::json(200, &json!({ "ok": true, "revoked": true })))
        })();
        res.unwrap_or_else(|e: OAuthError| e.answer(rules.slack))
    }

    /// The token endpoint of a client-credentials form: the account's own
    /// client, authenticating in the profile's style.
    pub(super) fn client_credentials(
        &mut self,
        v: usize,
        seen: &Seen,
        scope: &Vars,
    ) -> Response<Bytes> {
        let profile = Arc::clone(&self.vendors[v].profile);
        let res = (|| {
            let form = form_body(seen)?;
            if form.get("grant_type").map(String::as_str) != Some("client_credentials") {
                return Err(error(
                    400,
                    "unsupported_grant_type",
                    "grant_type must be client_credentials",
                ));
            }
            let (id, secret) = match (profile.client_auth, presented(seen, &form)?) {
                (ClientAuth::Basic, Presented::Basic(id, s))
                | (ClientAuth::Post, Presented::Post(id, s)) => (id, s),
                (expected, _) => {
                    return Err(invalid_client(format!(
                        "the client must authenticate with {expected:?}"
                    )));
                }
            };
            let a = self.vendors[v]
                .accounts
                .iter()
                .position(|a| a.typed.get("client_id") == Some(&id))
                .filter(|a| scope.is_empty() || self.account_for(v, scope) == Some(*a))
                .ok_or_else(|| invalid_client("unknown client"))?;
            if self.vendors[v].accounts[a].typed.get("client_secret") != Some(&secret) {
                return Err(invalid_client("wrong client secret"));
            }
            let existing = self.grants.iter().position(|g| {
                g.vendor == v
                    && g.account == a
                    && g.live
                    && g.kind == GrantKind::ClientCredentials
                    && g.client.as_deref() == Some(id.as_str())
            });
            let g = existing.unwrap_or_else(|| {
                self.new_grant(
                    v,
                    a,
                    GrantKind::ClientCredentials,
                    Some(id.clone()),
                    Vec::new(),
                    None,
                )
            });
            if self.grants[g].issued > 0 {
                self.vendors[v].stats.refreshes += 1;
            }
            let access = self.issue_access(g, profile.ttl);
            let mut body = json!({ "access_token": access, "token_type": "bearer" });
            if let Some(ttl) = profile.ttl {
                body["expires_in"] = json!(ttl);
            }
            Ok(wire::json(200, &body))
        })();
        res.unwrap_or_else(|e| e.answer(false))
    }
}

/// An unsigned JWT (`alg: none`) carrying `claims`, as a fake `id_token`.
fn unsigned_jwt(claims: &Value) -> String {
    use base64::Engine;
    let enc = |v: &Value| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string());
    format!(
        "{}.{}.",
        enc(&json!({ "alg": "none", "typ": "JWT" })),
        enc(claims)
    )
}
