//! Everything the vendors remember: installed vendors and their accounts,
//! clients, codes, grants and tokens, and every request seen. One lock
//! guards it all; nothing awaits while holding it.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use bytes::Bytes;
use connector_core::model::{
    ClientAuth, ClientId, ClientSet, OAuthClient, ProviderSecrets, Secret,
};
use connector_core::ports::outbound::Clock;
use http::Response;
use rsa::RsaPublicKey;
use serde_json::json;
use url::{Host, Url};

use super::profile::{AccountSpec, Api, FormCred, Kind, config_value, minted_fields, typed_value};
use super::template::Vars;
use super::{
    APP_ID_KEY, APP_PRIVATE_KEY, Down, MetadataFetch, Misbehave, Profile, Seen, Stats, StreamMode,
    app, wire,
};
use crate::canary::Canaries;

/// How long an authorization code lasts.
const CODE_TTL: u64 = 600;

pub(super) struct State {
    pub(super) clock: Arc<dyn Clock>,
    pub(super) canaries: Canaries,
    pub(super) vendors: Vec<Vendor>,
    hosts: BTreeMap<String, usize>,
    pub(super) tokens: HashMap<String, Token>,
    pub(super) refresh_tokens: HashMap<String, Refresh>,
    pub(super) codes: HashMap<String, Code>,
    pub(super) grants: Vec<Grant>,
    pub(super) requests: Vec<Seen>,
    pub(super) strays: Vec<Seen>,
    pub(super) metadata: Option<MetadataFetch>,
}

/// One installed vendor.
pub(super) struct Vendor {
    pub(super) profile: Arc<Profile>,
    /// The redirect URI its pre-registered clients (and app) send users back to.
    pub(super) redirect_uri: String,
    pub(super) clients: Vec<Client>,
    pub(super) accounts: Vec<Account>,
    pub(super) misbehave: Option<Misbehave>,
    pub(super) down: Option<Down>,
    pub(super) stream: StreamMode,
    pub(super) rotating: bool,
    pub(super) stats: Stats,
    pub(super) app_key: Option<RsaPublicKey>,
    /// Open MCP sessions by ID, and whether each has had
    /// `notifications/initialized`.
    pub(super) mcp_sessions: BTreeMap<String, bool>,
    /// Revocation requests are refused ([`super::Controls::refuse_revocations`]).
    pub(super) refuse_revocations: bool,
}

/// A registered OAuth client.
#[derive(Clone, Debug)]
pub(super) struct Client {
    pub(super) id: String,
    pub(super) secret: Option<String>,
    pub(super) auth: ClientAuth,
    pub(super) redirect_uris: Vec<String>,
}

/// An account and what it has at the vendor.
pub(super) struct Account {
    pub(super) spec: AccountSpec,
    /// Placeholder and config values: `shop`, `installation_id`, `team_id`.
    pub(super) config: Vars,
    /// What the account types into each form field.
    pub(super) typed: BTreeMap<String, String>,
    /// App install: whether the app is installed on this account.
    pub(super) installed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GrantKind {
    /// An OAuth grant (codes, refresh tokens, MCP).
    OAuth,
    /// An app-install user sign-in, good only for the installation list.
    AppUser,
    /// An app installation; tokens are minted with the app's key.
    Installation,
    /// A user's own client credentials.
    ClientCredentials,
}

pub(super) struct Grant {
    pub(super) vendor: usize,
    pub(super) account: usize,
    pub(super) client: Option<String>,
    pub(super) scopes: Vec<String>,
    pub(super) resource: Option<String>,
    pub(super) kind: GrantKind,
    pub(super) live: bool,
    /// Access tokens issued so far; the first one is not a refresh.
    pub(super) issued: usize,
}

pub(super) struct Token {
    pub(super) grant: usize,
    pub(super) expires_at: Option<u64>,
}

pub(super) struct Refresh {
    pub(super) grant: usize,
    pub(super) spent: bool,
}

#[derive(Clone)]
pub(super) struct Code {
    pub(super) vendor: usize,
    pub(super) account: usize,
    pub(super) client: String,
    /// Set when the authorize request carried one; the exchange must repeat it.
    pub(super) redirect_uri: Option<String>,
    pub(super) challenge: Option<String>,
    pub(super) scopes: Vec<String>,
    pub(super) resource: Option<String>,
    pub(super) expires_at: u64,
    pub(super) used: bool,
    /// The grant issued from it, killed if the code is replayed.
    pub(super) grant: Option<usize>,
    pub(super) kind: GrantKind,
}

/// Why a presented token is no good.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dead {
    Missing,
    Unknown,
    Expired,
    Revoked,
}

/// What `Transport` does with a request.
pub(super) enum Handled {
    /// Nothing answers (a stray, or a vendor that refuses connections).
    Refused,
    /// An answer, streamed as the vendor's mode says.
    Answer(Response<Bytes>, StreamMode),
}

impl State {
    pub(super) fn new(clock: Arc<dyn Clock>, canaries: Canaries) -> Self {
        State {
            clock,
            canaries,
            vendors: Vec::new(),
            hosts: BTreeMap::new(),
            tokens: HashMap::new(),
            refresh_tokens: HashMap::new(),
            codes: HashMap::new(),
            grants: Vec::new(),
            requests: Vec::new(),
            strays: Vec::new(),
            metadata: None,
        }
    }

    pub(super) fn now(&self) -> u64 {
        self.clock.now()
    }

    pub(super) fn vendor_named(&self, name: &str) -> Option<usize> {
        self.vendors.iter().position(|v| v.profile.name == name)
    }

    pub(super) fn install(&mut self, profile: Profile, redirect_uri: &Url) -> ProviderSecrets {
        assert!(
            self.vendor_named(&profile.name).is_none(),
            "a vendor named {} is already installed",
            profile.name
        );
        let v = self.vendors.len();
        let keys = profile.config_keys();
        let form = match &profile.kind {
            Kind::Form(f) => Some(f),
            _ => None,
        };
        let minted = minted_fields(form, profile.fields());
        let accounts: Vec<Account> = profile
            .accounts
            .iter()
            .enumerate()
            .map(|(i, spec)| {
                let config: Vars = keys
                    .iter()
                    .map(|(k, pattern)| (k.clone(), config_value(i, spec, k, pattern.as_deref())))
                    .collect();
                let typed = profile
                    .fields()
                    .iter()
                    .map(|f| {
                        let value = if minted.contains(&f.name) {
                            self.canaries.mint(&f.name)
                        } else if let Some(c) = config.get(&f.name) {
                            c.clone()
                        } else {
                            typed_value(spec, f)
                        };
                        (f.name.clone(), value)
                    })
                    .collect();
                Account {
                    spec: spec.clone(),
                    config,
                    typed,
                    installed: false,
                }
            })
            .collect();

        let mut secrets = ProviderSecrets::default();
        let mut clients = Vec::new();
        if matches!(profile.kind, Kind::OAuth(_) | Kind::App(_)) {
            let auth = profile.client_auth;
            let ids = std::iter::once(format!("{}-client", profile.name))
                .chain((1..=profile.retired).map(|i| format!("{}-retired-{i}", profile.name)));
            for id in ids {
                let secret =
                    (auth != ClientAuth::None).then(|| self.canaries.mint("client_secret"));
                clients.push(Client {
                    id,
                    secret,
                    auth,
                    redirect_uris: vec![redirect_uri.as_str().to_owned()],
                });
            }
            let oauth = |c: &Client| OAuthClient {
                id: ClientId(c.id.clone()),
                secret: c.secret.clone().map(Secret),
                auth: c.auth,
            };
            secrets.clients = Some(ClientSet {
                current: oauth(&clients[0]),
                retired: clients[1..].iter().map(oauth).collect(),
            });
        }
        let mut app_key = None;
        if matches!(profile.kind, Kind::App(_)) {
            let pem = app::app_key_pem();
            self.canaries.register(&pem);
            secrets
                .keys
                .insert(APP_ID_KEY.into(), Secret(super::profile::APP_ID.into()));
            secrets.keys.insert(APP_PRIVATE_KEY.into(), Secret(pem));
            app_key = Some(app::app_public_key());
        }

        let mut hosts: Vec<String> = Vec::new();
        for pattern in profile.host_patterns() {
            if pattern.vars().next().is_none() {
                hosts.extend(pattern.fill(&Vars::new()));
            } else {
                hosts.extend(accounts.iter().filter_map(|a| pattern.fill(&a.config)));
            }
        }
        for host in hosts {
            let parsed = Host::parse(&host).unwrap_or_else(|e| panic!("{host}: {e}"));
            let parsed = match &parsed {
                Host::Domain(d) => Host::Domain(d.as_str()),
                Host::Ipv4(ip) => Host::Ipv4(*ip),
                Host::Ipv6(ip) => Host::Ipv6(*ip),
            };
            assert!(
                !wire::private_host(&parsed),
                "{}: {host} is a private or internal address",
                profile.name
            );
            if let Some(other) = self.hosts.get(&host).filter(|o| **o != v) {
                panic!(
                    "{}: {host} is already served by {}",
                    profile.name, self.vendors[*other].profile.name
                );
            }
            self.hosts.insert(host, v);
        }

        let rotating = profile.refresh == Some(true);
        self.vendors.push(Vendor {
            profile: Arc::new(profile),
            redirect_uri: redirect_uri.as_str().to_owned(),
            clients,
            accounts,
            misbehave: None,
            down: None,
            stream: StreamMode::Whole,
            rotating,
            stats: Stats::default(),
            app_key,
            mcp_sessions: BTreeMap::new(),
            refuse_revocations: false,
        });
        secrets
    }

    pub(super) fn typed(&self, name: &str, account: &str, field: &str) -> Option<String> {
        let v = self.vendor_named(name)?;
        let a = self.account_named(v, account)?;
        self.vendors[v].accounts[a].typed.get(field).cloned()
    }

    pub(super) fn account_named(&self, v: usize, id: &str) -> Option<usize> {
        self.vendors[v]
            .accounts
            .iter()
            .position(|a| a.spec.id == id)
    }

    /// The account whose config holds every value in `vars` (a shop captured
    /// from a host); `None` if no account does.
    pub(super) fn account_for(&self, v: usize, vars: &Vars) -> Option<usize> {
        self.vendors[v]
            .accounts
            .iter()
            .position(|a| vars.iter().all(|(k, val)| a.config.get(k) == Some(val)))
    }

    pub(super) fn client(&self, v: usize, id: &str) -> Option<Client> {
        self.vendors[v].clients.iter().find(|c| c.id == id).cloned()
    }

    pub(super) fn new_grant(
        &mut self,
        vendor: usize,
        account: usize,
        kind: GrantKind,
        client: Option<String>,
        scopes: Vec<String>,
        resource: Option<String>,
    ) -> usize {
        self.grants.push(Grant {
            vendor,
            account,
            client,
            scopes,
            resource,
            kind,
            live: true,
            issued: 0,
        });
        self.grants.len() - 1
    }

    /// A new access token on `grant`, living `ttl` seconds (or forever).
    pub(super) fn issue_access(&mut self, grant: usize, ttl: Option<u64>) -> String {
        let label = match self.grants[grant].kind {
            GrantKind::Installation => "installation_token",
            GrantKind::AppUser => "user_token",
            GrantKind::OAuth | GrantKind::ClientCredentials => "access_token",
        };
        let token = self.canaries.mint(label);
        let expires_at = ttl.map(|t| self.now() + t);
        self.tokens
            .insert(token.clone(), Token { grant, expires_at });
        self.grants[grant].issued += 1;
        token
    }

    pub(super) fn issue_refresh(&mut self, grant: usize) -> String {
        let token = self.canaries.mint("refresh_token");
        self.refresh_tokens.insert(
            token.clone(),
            Refresh {
                grant,
                spent: false,
            },
        );
        token
    }

    pub(super) fn issue_code(&mut self, code: Code) -> String {
        let value = self.canaries.mint("code");
        self.codes.insert(value.clone(), code);
        value
    }

    pub(super) fn code_expiry(&self) -> u64 {
        self.now() + CODE_TTL
    }

    /// The grant behind access token `token` at vendor `v`, if it is live,
    /// unexpired and of one of `kinds`.
    pub(super) fn token_grant(
        &self,
        v: usize,
        token: Option<&str>,
        kinds: &[GrantKind],
    ) -> Result<usize, Dead> {
        let token = token.ok_or(Dead::Missing)?;
        let t = self.tokens.get(token).ok_or(Dead::Unknown)?;
        let g = &self.grants[t.grant];
        if g.vendor != v || !kinds.contains(&g.kind) {
            return Err(Dead::Unknown);
        }
        if !g.live {
            return Err(Dead::Revoked);
        }
        if t.expires_at.is_some_and(|at| at <= self.now()) {
            return Err(Dead::Expired);
        }
        Ok(t.grant)
    }

    /// The grant a token (access or refresh) at vendor `v` belongs to.
    pub(super) fn any_token_grant(&self, v: usize, token: &str) -> Option<usize> {
        let g = self
            .tokens
            .get(token)
            .map(|t| t.grant)
            .or_else(|| self.refresh_tokens.get(token).map(|r| r.grant))?;
        (self.grants[g].vendor == v).then_some(g)
    }

    /// Ends every grant of `account` at vendor `v`; form credentials are
    /// replaced (the old key or password stops working) and app installs
    /// removed.
    pub(super) fn revoke_account(&mut self, v: usize, account: &str) {
        let Some(a) = self.account_named(v, account) else {
            return;
        };
        for g in self
            .grants
            .iter_mut()
            .filter(|g| g.vendor == v && g.account == a)
        {
            g.live = false;
        }
        let profile = Arc::clone(&self.vendors[v].profile);
        if let Kind::Form(form) = &profile.kind {
            for name in minted_fields(Some(form), &form.fields) {
                let fresh = self.canaries.mint(&name);
                self.vendors[v].accounts[a].typed.insert(name, fresh);
            }
        }
        self.vendors[v].accounts[a].installed = false;
    }

    /// Gives every client of vendor `v` that has a secret a new one; the
    /// old secret stops authenticating. Codes, grants and tokens are untouched.
    pub(super) fn rotate_client_secrets(&mut self, v: usize) {
        let canaries = self.canaries.clone();
        for client in &mut self.vendors[v].clients {
            if client.secret.is_some() {
                client.secret = Some(canaries.mint("client_secret"));
            }
        }
    }

    pub(super) fn expire_tokens(&mut self, v: usize) {
        let now = self.now();
        let grants = &self.grants;
        for t in self.tokens.values_mut() {
            if grants[t.grant].vendor == v {
                t.expires_at = Some(t.expires_at.map_or(now, |at| at.min(now)));
            }
        }
    }

    pub(super) fn stats(&self, v: usize) -> Stats {
        let now = self.now();
        let usable = |g: usize| {
            self.tokens
                .values()
                .any(|t| t.grant == g && t.expires_at.is_none_or(|at| at > now))
                || self
                    .refresh_tokens
                    .values()
                    .any(|r| r.grant == g && !r.spent)
        };
        let live_grants = self
            .grants
            .iter()
            .enumerate()
            .filter(|(i, g)| g.vendor == v && g.live && g.kind != GrantKind::AppUser && usable(*i))
            .count();
        Stats {
            live_grants,
            ..self.vendors[v].stats.clone()
        }
    }

    /// The vendor serving `url`, if any: https on the default port, a host
    /// name some installed vendor answers on.
    fn route(&self, url: &Url) -> Option<usize> {
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        match url.host()? {
            Host::Domain(d) => self.hosts.get(d).copied(),
            Host::Ipv4(_) | Host::Ipv6(_) => None,
        }
    }

    pub(super) fn route_page(&self, url: &Url) -> Option<usize> {
        self.route(url)
    }

    /// Whether `seen` is a POST to an endpoint that issues tokens or
    /// clients: an OAuth token endpoint (codes, refresh tokens), a
    /// client-credentials token endpoint, an app's installation or user
    /// token endpoint, or an MCP authorization server's `/token` or
    /// `/register`.
    pub(super) fn issues_tokens(&self, seen: &Seen) -> bool {
        if seen.method != http::Method::POST {
            return false;
        }
        let Some(v) = self.route(&seen.url) else {
            return false;
        };
        let url = &seen.url;
        match &self.vendors[v].profile.kind {
            Kind::OAuth(o) => o.token.matches(url).is_some(),
            Kind::App(a) => a.token.matches(url).is_some() || a.user_token.matches(url).is_some(),
            Kind::Form(f) => {
                matches!(&f.credential, FormCred::ClientCredentials(t) if t.matches(url).is_some())
            }
            Kind::Mcp(m) => {
                url.host_str().and_then(|h| m.server_at(h)).is_none()
                    && matches!(url.path(), "/token" | "/register")
            }
            Kind::Site => false,
        }
    }

    pub(super) fn handle(&mut self, seen: &Seen) -> Handled {
        self.requests.push(seen.clone());
        let Some(v) = self.route(&seen.url) else {
            self.strays.push(seen.clone());
            return Handled::Refused;
        };
        let mode = self.vendors[v].stream;
        match self.vendors[v].down {
            Some(Down::Refused) => return Handled::Refused,
            Some(Down::Unavailable503) => {
                return Handled::Answer(wire::text(503, "service unavailable"), mode);
            }
            None => {}
        }
        Handled::Answer(self.dispatch(v, seen), mode)
    }

    fn dispatch(&mut self, v: usize, seen: &Seen) -> Response<Bytes> {
        let profile = Arc::clone(&self.vendors[v].profile);
        if let Some(f) = profile.fixed.iter().find(|f| f.matches(&seen.url)) {
            // The fixed answer's own Content-Type, if it names one, replaces
            // the default instead of being sent beside it.
            let is_type = |k: &str| k.eq_ignore_ascii_case(http::header::CONTENT_TYPE.as_str());
            let content_type = f
                .headers
                .iter()
                .find(|(k, _)| is_type(k))
                .map_or("application/octet-stream", |(_, v)| v.as_str());
            let headers: Vec<(&str, String)> = f
                .headers
                .iter()
                .filter(|(k, _)| !is_type(k))
                .map(|(k, val)| (k.as_str(), val.clone()))
                .collect();
            return wire::answer(f.status, &headers, content_type, f.body.clone());
        }
        let post = seen.method == http::Method::POST;
        match &profile.kind {
            Kind::OAuth(o) => {
                if let Some(vars) = o.token.matches(&seen.url) {
                    return if post {
                        let rules = self.rules(v);
                        self.token_endpoint(v, seen, &vars, &rules)
                    } else {
                        not_allowed()
                    };
                }
                if let Some(vars) = o.revoke.as_ref().and_then(|r| r.matches(&seen.url)) {
                    let _ = vars;
                    return if seen.method == o.revoke_method {
                        let rules = self.rules(v);
                        self.revoke_endpoint(v, seen, &rules)
                    } else {
                        not_allowed()
                    };
                }
                if o.authorize.matches(&seen.url).is_some() {
                    return browser_only();
                }
            }
            Kind::App(a) => {
                if let Some(vars) = a.token.matches(&seen.url) {
                    return if post {
                        self.mint_installation_token(v, seen, &vars)
                    } else {
                        not_allowed()
                    };
                }
                if a.user_token.matches(&seen.url).is_some() {
                    return if post {
                        let rules = self.rules(v);
                        self.user_token_endpoint(v, seen, &rules)
                    } else {
                        not_allowed()
                    };
                }
                if a.installations.matches(&seen.url).is_some() {
                    return self.installations(v, seen);
                }
                if a.install.matches(&seen.url).is_some() {
                    return browser_only();
                }
            }
            Kind::Form(f) => {
                if let FormCred::ClientCredentials(t) = &f.credential
                    && let Some(vars) = t.matches(&seen.url)
                {
                    return if post {
                        self.client_credentials(v, seen, &vars)
                    } else {
                        not_allowed()
                    };
                }
            }
            Kind::Mcp(m) => return self.mcp(v, m, seen),
            Kind::Site => {}
        }
        let Some(host) = seen.url.host_str() else {
            return not_found();
        };
        // The API whose base URL the request continues (the longest base
        // path wins), or one naming the host in `allowed_hosts` (a base-URL
        // override, at any path).
        let mut best: Option<(usize, &Api, Vars, String)> = None;
        for api in &profile.apis {
            let mut vars = Vars::new();
            if api.host.matches(host, &mut vars)
                && let Some(rest) = api.base.strip_prefix(seen.url.path(), &mut vars)
                && best.as_ref().is_none_or(|b| api.base.depth() > b.0)
            {
                best = Some((api.base.depth(), api, vars, rest));
            }
            for allowed in &api.allowed {
                let mut vars = Vars::new();
                if allowed.matches(host, &mut vars) && best.is_none() {
                    best = Some((0, api, vars, seen.url.path().to_owned()));
                }
            }
        }
        if let Some((_, api, vars, rest)) = best {
            return self.api(v, api, seen, &vars, &rest);
        }
        not_found()
    }
}

pub(super) fn not_found() -> Response<Bytes> {
    wire::json(404, &json!({ "error": "not_found" }))
}

fn not_allowed() -> Response<Bytes> {
    wire::json(405, &json!({ "error": "method_not_allowed" }))
}

/// The authorize and install pages are for browsers ([`super::FakeVendor::browse`]).
fn browser_only() -> Response<Bytes> {
    wire::text(400, "this page is for a browser, not a server")
}

impl State {
    /// A browser opening `url`: an authorize page or an install page.
    pub(super) fn browse(
        &mut self,
        url: &Url,
        consent: &super::Consent,
    ) -> Result<Url, super::Refusal> {
        use super::Refusal;
        let v = self.route_page(url).ok_or(Refusal::UnknownHost)?;
        if self.vendors[v].down.is_some() {
            return Err(Refusal::BadRequest("the vendor is down".into()));
        }
        let profile = Arc::clone(&self.vendors[v].profile);
        let not_a_page = || Refusal::BadRequest(format!("{url} is not a sign-in page"));
        match &profile.kind {
            Kind::OAuth(o) => {
                let scope = o.authorize.matches(url).ok_or_else(not_a_page)?;
                let rules = self.rules(v);
                self.authorize(v, url, &scope, consent, &rules)
            }
            Kind::Mcp(m) => {
                if url.host_str().map(str::to_owned) != m.issuer_host()
                    || url.path() != "/authorize"
                {
                    return Err(not_a_page());
                }
                let rules = self.rules(v);
                self.authorize(v, url, &Vars::new(), consent, &rules)
            }
            Kind::App(a) => {
                a.install.matches(url).ok_or_else(not_a_page)?;
                self.install_page(v, url, consent)
            }
            Kind::Form(_) | Kind::Site => Err(not_a_page()),
        }
    }
}
