//! Everything the mock vendor remembers: clients, codes, grants, tokens,
//! rate-limit windows, armed faults, and its clock.

use std::{
    collections::{BTreeMap, HashMap},
    time::Duration,
};

use axum::response::Response;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};

use super::{
    Fault, Recorded,
    api_key::KeyApi,
    drive::Drive,
    http::{self, Incoming},
    oauth::{DEFAULT_USER, Decision},
    site::{Route, Site},
};
use crate::{
    Profile,
    manifest::{Advance, ArmFault, CONTROL_PREFIX, ConsentRequest, ControlError, Redirect},
};

/// How long an authorization code lasts: RFC 6749 4.1.2 recommends at most
/// ten minutes.
pub(crate) const CODE_LIFETIME: Duration = Duration::from_secs(600);

pub(crate) struct Client {
    /// `None` for a public client.
    pub secret: Option<String>,
    /// The redirect URIs registered through DCR; `None` when the mock was
    /// never told them (CIMD and the vendor-side app).
    pub redirect_uris: Option<Vec<String>>,
    /// Registered through DCR, so the vendor can forget it.
    pub dynamic: bool,
    /// A Client ID Metadata Document URL the vendor took at authorization.
    pub cimd: bool,
}

pub(crate) struct Code {
    pub client_id: String,
    /// The vendor user who consented.
    pub user: String,
    pub redirect_uri: String,
    pub scopes: Vec<String>,
    pub challenge: Option<Challenge>,
    pub expires_at: Duration,
    /// The grant a first exchange made. A second exchange revokes it.
    pub redeemed: Option<usize>,
}

pub(crate) struct Challenge {
    pub value: String,
    pub s256: bool,
}

pub(crate) struct Grant {
    /// The grant's id, in its tokens when the profile is
    /// `workers_oauth_provider`.
    pub id: String,
    pub client_id: String,
    /// The vendor user who consented, and the redirect URI they consented
    /// through.
    pub user: String,
    pub redirect_uri: String,
    pub scopes: Vec<String>,
    pub revoked: bool,
}

pub(crate) struct AccessToken {
    pub grant: usize,
    pub expires_at: Option<Duration>,
}

pub(crate) struct RefreshToken {
    pub grant: usize,
    pub expires_at: Option<Duration>,
    /// Set once a rotating refresh replaced this token.
    pub rotated: Option<Rotated>,
}

#[derive(Clone)]
pub(crate) struct Rotated {
    pub at: Duration,
    /// The refresh token that replaced this one.
    pub successor: String,
}

pub(crate) struct Window {
    pub started: Duration,
    pub requests: u32,
}

pub(crate) struct State {
    pub profile: Profile,
    pub site: Site,
    /// The mock's clock: time since it started. Only `advance` moves it.
    pub now: Duration,
    pub clients: HashMap<String, Client>,
    pub codes: HashMap<String, Code>,
    pub grants: Vec<Grant>,
    pub access_tokens: HashMap<String, AccessToken>,
    pub refresh_tokens: HashMap<String, RefreshToken>,
    /// Rate-limit windows by access token.
    pub windows: HashMap<String, Window>,
    /// Whether the profile's rate limit is counted.
    pub rate_limited: bool,
    pub faults: Vec<(Fault, u32)>,
    pub recorded: Recorded,
    pub drive: Drive,
    /// The key-only API, when the profile has one.
    pub key_api: Option<KeyApi>,
}

impl State {
    pub fn new(profile: Profile, site: Site, key_api: Option<KeyApi>) -> Self {
        Self {
            key_api,
            drive: Drive::new(&site.origin),
            profile,
            site,
            now: Duration::ZERO,
            clients: HashMap::new(),
            codes: HashMap::new(),
            grants: Vec::new(),
            access_tokens: HashMap::new(),
            refresh_tokens: HashMap::new(),
            windows: HashMap::new(),
            rate_limited: true,
            faults: Vec::new(),
            recorded: Recorded::default(),
        }
    }

    pub fn respond(&mut self, request: &Incoming) -> Response {
        let method = request.method.as_str();
        if let Some(action) = request.path.strip_prefix(CONTROL_PREFIX) {
            return self.control(action, request);
        }
        match self.site.route(&request.path) {
            Route::Document(document) if method == "GET" => http::json(200, document),
            Route::Document(_) => http::method_not_allowed("GET"),
            Route::Authorize if method == "GET" => self.authorize(request),
            Route::Authorize if method == "POST" => self.submit_consent(request),
            Route::Authorize => http::method_not_allowed("GET, POST"),
            Route::Token | Route::Register | Route::Revoke if method != "POST" => {
                http::method_not_allowed("POST")
            }
            Route::Token => {
                let params = request.body_params();
                let revocation = http::param(&params, "grant_type").is_none()
                    && http::param(&params, "token").is_some();
                if revocation && self.site.revokes_at_token_endpoint() {
                    self.revoke(&params)
                } else {
                    self.token(request, &params)
                }
            }
            Route::Register => self.register(request),
            Route::Revoke => self.revoke(&request.body_params()),
            Route::Mcp => self.mcp(request),
            Route::BareMcp => self.bare_mcp(request),
            Route::Drive => self.drive(request),
            Route::ApiKey => self.api_key(request),
            Route::NotFound => http::empty(404),
        }
    }

    /// The control API (`CONTROL_PREFIX` in manifest.rs). Consent goes
    /// through the same path as [`MockVendor::try_consent`](super::MockVendor::try_consent),
    /// so it meets armed faults exactly as an in-process test's would; the
    /// other calls touch only the clock, the faults, or the record.
    fn control(&mut self, action: &str, request: &Incoming) -> Response {
        let expected = match action {
            "/consent" | "/deny" | "/advance" | "/fault" => "POST",
            "/recorded" => "GET",
            _ => return http::empty(404),
        };
        if request.method.as_str() != expected {
            return http::method_not_allowed(expected);
        }
        match action {
            "/consent" | "/deny" => {
                let Ok(input) = serde_json::from_slice::<ConsentRequest>(&request.body) else {
                    return control_error(400, "invalid JSON");
                };
                let grant: Option<Vec<&str>> = input
                    .grant
                    .as_ref()
                    .map(|scopes| scopes.iter().map(String::as_str).collect());
                let decision = if action == "/deny" {
                    Decision::Deny
                } else {
                    Decision::Grant(grant.as_deref())
                };
                let user = input.user.as_deref().unwrap_or(DEFAULT_USER);
                match self.answer(&input.authorization_url, decision, user) {
                    Ok(redirect) => control_json(200, &Redirect { redirect }),
                    Err(reason) => control_error(422, &reason),
                }
            }
            "/advance" => {
                let Ok(input) = serde_json::from_slice::<Advance>(&request.body) else {
                    return control_error(400, "invalid JSON");
                };
                self.now += Duration::from_secs(input.seconds);
                http::empty(204)
            }
            "/fault" => {
                let Ok(input) = serde_json::from_slice::<ArmFault>(&request.body) else {
                    return control_error(400, "invalid JSON");
                };
                if input.times > 0 {
                    self.faults.push((input.fault, input.times));
                }
                http::empty(204)
            }
            _ => control_json(200, &self.recorded),
        }
    }

    /// Takes one use of the first armed fault that `matches`.
    pub fn take_fault(&mut self, matches: impl Fn(&Fault) -> bool) -> Option<Fault> {
        let index = self.faults.iter().position(|(fault, _)| matches(fault))?;
        let (fault, times) = &mut self.faults[index];
        let fault = fault.clone();
        *times -= 1;
        if *times == 0 {
            self.faults.remove(index);
        }
        Some(fault)
    }

    /// `Fault::ForgetClients`, on a request that names a client.
    pub fn forget_clients_if_armed(&mut self) {
        if self
            .take_fault(|fault| *fault == Fault::ForgetClients)
            .is_some()
        {
            self.clients.retain(|_, client| !client.dynamic);
        }
    }

    /// `Fault::RevokeAll`, on a request that presents a token.
    pub fn revoke_all_if_armed(&mut self) {
        if self
            .take_fault(|fault| *fault == Fault::RevokeAll)
            .is_some()
        {
            for grant in &mut self.grants {
                grant.revoked = true;
            }
        }
    }

    /// The grant an exchange of `code` makes.
    pub fn new_grant(&mut self, code: &str) -> Option<usize> {
        let code = self.codes.get(code)?;
        let grant = Grant {
            id: format!("{:016x}", rand::random::<u64>()),
            client_id: code.client_id.clone(),
            user: code.user.clone(),
            redirect_uri: code.redirect_uri.clone(),
            scopes: code.scopes.clone(),
            revoked: false,
        };
        self.grants.push(grant);
        Some(self.grants.len() - 1)
    }

    /// A new token of `grant`: `userId:grantId:secret` at a
    /// workers-oauth-provider vendor, else an opaque secret.
    fn new_token(&self, grant: usize, prefix: &str) -> String {
        let value = secret(prefix);
        if self.profile.token.workers_oauth_provider {
            let grant = &self.grants[grant];
            format!("{}:{}:{value}", grant.user, grant.id)
        } else {
            value
        }
    }

    /// workers-oauth-provider's `revokeExistingGrants`: a new consent
    /// revokes the same user's older grants to the same client (and, for a
    /// CIMD client, the same redirect URI).
    pub fn revoke_existing_grants(&mut self, client_id: &str, user: &str, redirect_uri: &str) {
        if !self.profile.token.workers_oauth_provider {
            return;
        }
        let cimd = self
            .clients
            .get(client_id)
            .is_some_and(|client| client.cimd);
        for grant in &mut self.grants {
            if grant.client_id == client_id
                && grant.user == user
                && (!cimd || grant.redirect_uri == redirect_uri)
            {
                grant.revoked = true;
            }
        }
    }

    pub fn issue_access_token(&mut self, grant: usize) -> String {
        let token = self.new_token(grant, "mock-at");
        let token = jwt(&self.profile.token.jwt_claims, token);
        let lifetime = self.profile.token.access_token_lifetime_seconds;
        self.access_tokens.insert(
            token.clone(),
            AccessToken {
                grant,
                expires_at: lifetime.map(|seconds| self.now + Duration::from_secs(seconds)),
            },
        );
        token
    }

    pub fn issue_refresh_token(&mut self, grant: usize) -> String {
        let token = self.new_token(grant, "mock-rt");
        let lifetime = self.profile.token.refresh_token_lifetime_seconds;
        self.refresh_tokens.insert(
            token.clone(),
            RefreshToken {
                grant,
                expires_at: lifetime.map(|seconds| self.now + Duration::from_secs(seconds)),
                rotated: None,
            },
        );
        token
    }

    /// Whether `token` is an access token that still works.
    pub fn access_token_works(&self, token: &str) -> bool {
        self.access_tokens.get(token).is_some_and(|access| {
            !self.grants[access.grant].revoked && access.expires_at.is_none_or(|at| self.now < at)
        })
    }
}

fn control_json(code: u16, value: &impl serde::Serialize) -> Response {
    match serde_json::to_string(value) {
        Ok(body) => http::body(code, "application/json", body),
        Err(_) => http::empty(500),
    }
}

fn control_error(code: u16, reason: &str) -> Response {
    control_json(
        code,
        &ControlError {
            error: reason.to_owned(),
        },
    )
}

/// A profile's TOML value as the JSON it stands for.
pub(crate) fn to_json(value: &toml::Value) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// `token` as a JWT's signature, after a header and `claims` as its payload;
/// `token` itself when there are no claims.
fn jwt(claims: &BTreeMap<String, toml::Value>, token: String) -> String {
    if claims.is_empty() {
        return token;
    }
    let payload: serde_json::Map<String, Value> = claims
        .iter()
        .map(|(name, value)| (name.clone(), to_json(value)))
        .collect();
    let encode = |value: &Value| URL_SAFE_NO_PAD.encode(value.to_string());
    format!(
        "{}.{}.{token}",
        encode(&json!({"alg": "RS256", "typ": "JWT"})),
        encode(&Value::Object(payload))
    )
}

/// A synthetic secret: `mock-at-…`, `mock-rt-…`. Never a real vendor's.
pub(crate) fn secret(prefix: &str) -> String {
    format!("{prefix}-{:032x}", rand::random::<u128>())
}
