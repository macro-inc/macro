//! What a vendor is: built from a definition, for an MCP server, or as a
//! plain site, then tuned with the builder methods on [`Profile`].

use std::collections::{BTreeMap, BTreeSet};

use bytes::Bytes;
use connector_core::model::ClientAuth;
use connector_core::provider_def::{
    ApiDef, AuthDef, ConnectDef, FieldDef, FormCredential, IdentifyDef, ProviderDef,
};
use regex::Regex;
use url::Url;

use super::template::{HostPattern, PathPattern, UrlPattern, Vars};
use super::{McpRegistration, Profile};

/// GitHub's own sign-in and installation-list endpoints, used when an
/// `app_install` definition doesn't name its own.
const GITHUB_USER_TOKEN: &str = "https://github.com/login/oauth/access_token";
const GITHUB_INSTALLATIONS: &str = "https://api.github.com/user/installations";
/// The app ID every app-install vendor reports.
pub(super) const APP_ID: &str = "424242";
/// Installation IDs are this plus the account's index.
const FIRST_INSTALLATION: usize = 4200;
/// Access tokens' default lifetime where a definition says nothing.
const DEFAULT_TTL: u64 = 3600;

/// How the vendor hands out a credential.
#[derive(Clone, Debug)]
pub(super) enum Kind {
    OAuth(OAuth),
    App(App),
    Form(Form),
    Mcp(Mcp),
    /// Only fixed routes (see [`Profile::serve`]).
    Site,
}

/// An OAuth authorization server for a catalog app.
#[derive(Clone, Debug)]
pub(super) struct OAuth {
    pub(super) authorize: UrlPattern,
    pub(super) token: UrlPattern,
    pub(super) revoke: Option<UrlPattern>,
    /// Parameters the authorize URL must carry exactly: the template's own
    /// query and the definition's `params`.
    pub(super) params: Vec<(String, String)>,
    pub(super) ask_first: Vec<FieldSpec>,
    /// `token_path` split on `.`; empty means the top-level `access_token`.
    pub(super) token_path: Vec<String>,
    /// Config to put in the token response: key → JSON pointer.
    pub(super) token_config: Vec<(String, String)>,
    /// Token requests come as a JSON object, not a form (hooks
    /// `token_request: json_basic_token` and `json_post_token`).
    pub(super) json_token: bool,
    /// The method revocations come with: `POST`, or `DELETE` (hooks
    /// `revoker: meta_revoke` and `github_revoke`).
    pub(super) revoke_method: http::Method,
}

/// Where GitHub deletes an OAuth app's grant (hook `revoker: github_revoke`).
const GITHUB_REVOKE: &str = "https://api.github.com/applications/{client_id}/token";

/// A GitHub-App-style install with app-minted installation tokens.
#[derive(Clone, Debug)]
pub(super) struct App {
    pub(super) install: UrlPattern,
    /// `.../app/installations/{installation_id}/access_tokens`.
    pub(super) token: UrlPattern,
    /// Where the install's user `code` is exchanged (the ownership check).
    pub(super) user_token: UrlPattern,
    /// The installing user's installations.
    pub(super) installations: UrlPattern,
}

/// A form the user types a credential into.
#[derive(Clone, Debug)]
pub(super) struct Form {
    pub(super) fields: Vec<FieldSpec>,
    pub(super) credential: FormCred,
}

/// Which credential a form makes.
#[derive(Clone, Debug)]
pub(super) enum FormCred {
    /// The one non-config field, sent as-is.
    Key(String),
    /// `username` and `password`.
    Basic,
    /// `client_id` and `client_secret`, exchanged at this token URL.
    ClientCredentials(UrlPattern),
}

/// A form field or an `ask_first` field.
#[derive(Clone, Debug)]
pub(super) struct FieldSpec {
    pub(super) name: String,
    pub(super) secret: bool,
    pub(super) config: bool,
    pub(super) pattern: Option<String>,
}

impl From<&FieldDef> for FieldSpec {
    fn from(f: &FieldDef) -> Self {
        FieldSpec {
            name: f.name.clone(),
            secret: f.secret,
            config: f.config,
            pattern: f.pattern.clone(),
        }
    }
}

/// An MCP server and its authorization server.
#[derive(Clone, Debug)]
pub(super) struct Mcp {
    /// The server's host: a name, or one with a placeholder each account
    /// fills from its config (`{subdomain}.zendesk.com`: one server per
    /// account, one authorization server for all).
    pub(super) host: HostPattern,
    /// The server URL's path, e.g. `/mcp`.
    pub(super) path: String,
    /// How the resource metadata writes the server URL as `resource`:
    /// exactly as `url` serializes it (a catalog definition, as Macro
    /// Connect sent it), or without the slash of a root URL (a server named
    /// by URL).
    pub(super) url_resource: bool,
    /// The authorization server's issuer, e.g. `https://auth.mcp.example.com`.
    pub(super) issuer: String,
    pub(super) registration: McpRegistration,
    /// Whether token responses carry an `id_token` ([`Profile::mcp_id_token`]).
    pub(super) id_token: bool,
    /// Whether the authorization server has a userinfo endpoint
    /// ([`Profile::mcp_userinfo`]).
    pub(super) userinfo: bool,
    /// Whether the authorization server offers RFC 7009 revocation (a
    /// `revocation_endpoint` and `/revoke`); see [`Profile::mcp_revocation`].
    pub(super) revocation: bool,
    /// `scopes_supported`; the first is the one a 401 challenges for.
    pub(super) scopes: Vec<String>,
    /// Scopes every authorize request must ask for (a catalog definition's
    /// `scopes`); empty for a server named by URL.
    pub(super) required_scopes: Vec<String>,
    /// Parameters every authorize request must carry exactly (a catalog
    /// definition's `params`).
    pub(super) params: Vec<(String, String)>,
    /// What the connect page asks before authorizing: each placeholder of
    /// a per-account host, typed as the account's config value.
    pub(super) ask_first: Vec<FieldSpec>,
}

impl Mcp {
    /// The server at `host`, and the account values its host names. The
    /// authorization server's host is never a server, even where it fits a
    /// per-account pattern (`auth.zendesk.com`).
    pub(super) fn server_at(&self, host: &str) -> Option<(Url, Vars)> {
        let mut vars = Vars::new();
        if self.issuer_host().as_deref() == Some(host) || !self.host.matches(host, &mut vars) {
            return None;
        }
        let url = Url::parse(&format!("https://{host}{}", self.path)).ok()?;
        Some((url, vars))
    }

    /// The one server of a host with no placeholder.
    pub(super) fn fixed_server(&self) -> Option<Url> {
        let host = self.host.fill(&Vars::new())?;
        self.server_at(&host).map(|(url, _)| url)
    }

    /// Whether the host has a placeholder: one server per account.
    pub(super) fn per_account(&self) -> bool {
        self.host.vars().next().is_some()
    }

    /// `server` as its resource metadata writes it.
    pub(super) fn resource_of(&self, server: &Url) -> String {
        if self.url_resource || server.path() != "/" {
            server.as_str().to_owned()
        } else {
            server.origin().ascii_serialization()
        }
    }

    /// The server a `resource` names, if it is one of this vendor's, and
    /// the account values its host names.
    pub(super) fn server_of_resource(&self, resource: &str) -> Option<Vars> {
        let url = Url::parse(resource).ok()?;
        let (server, vars) = self.server_at(url.host_str()?)?;
        (self.resource_of(&server) == resource).then_some(vars)
    }

    /// The protected resource metadata URL of `server` (RFC 9728 §3.1,
    /// path inserted).
    pub(super) fn resource_metadata_url(server: &Url) -> String {
        let path = server.path().trim_end_matches('/');
        format!(
            "{}/.well-known/oauth-protected-resource{path}",
            server.origin().ascii_serialization()
        )
    }

    pub(super) fn endpoint(&self, path: &str) -> String {
        format!("{}{path}", self.issuer)
    }

    pub(super) fn issuer_host(&self) -> Option<String> {
        Url::parse(&self.issuer)
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned))
    }
}

/// One API the vendor serves, as `api` in a definition says. A vendor
/// serves its own definition's API, plus one per alias sharing its app.
#[derive(Clone, Debug)]
pub(super) struct Api {
    /// `base_url` as the definition writes it.
    pub(super) base_url: String,
    /// The base URL's host; placeholders fill whole labels.
    pub(super) host: HostPattern,
    /// The base URL's path, which every path-only request continues;
    /// placeholders fill whole segments.
    pub(super) base: PathPattern,
    /// `allowed_hosts`: served at any path, since a base-URL override
    /// names its whole path.
    pub(super) allowed: Vec<HostPattern>,
    pub(super) auth: ApiAuth,
    /// Headers every call must carry with exactly this value.
    pub(super) headers: Vec<(String, String)>,
    pub(super) identify: Option<Identify>,
    /// An own-client MCP server's endpoint path under the base URL
    /// (`oauth2_code` with `api.mcp_endpoint`): JSON-RPC there, and a
    /// request to `/` is sent there.
    pub(super) mcp_endpoint: Option<String>,
}

/// Where an API call carries its credential.
#[derive(Clone, Debug)]
pub(super) enum ApiAuth {
    Bearer,
    /// A header whose value is `prefix` + token + `suffix`.
    Header {
        name: String,
        prefix: String,
        suffix: String,
    },
    Query(String),
    Basic,
}

/// The identify request and where its answer puts things.
#[derive(Clone, Debug)]
pub(super) struct Identify {
    pub(super) method: http::Method,
    pub(super) path: PathPattern,
    pub(super) account_id: String,
    pub(super) label: String,
    /// Config key → pointer.
    pub(super) config: Vec<(String, String)>,
}

/// How the API says a token is dead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeadStyle {
    /// 401 with `WWW-Authenticate: Bearer error="invalid_token"`.
    Status401,
    /// HTTP 200 with `{"ok": false, "error": ...}`.
    SlackOkFalse,
}

/// An account the vendor knows.
#[derive(Clone, Debug)]
pub(super) struct AccountSpec {
    pub(super) id: String,
    pub(super) label: String,
    /// Config values chosen by the test instead of generated.
    pub(super) config: BTreeMap<String, String>,
}

/// A fixed answer at one URL, for any method, needing no credential.
#[derive(Clone, Debug)]
pub(super) struct Fixed {
    pub(super) url: Url,
    pub(super) status: u16,
    pub(super) headers: Vec<(String, String)>,
    pub(super) body: Bytes,
}

impl Fixed {
    pub(super) fn matches(&self, url: &Url) -> bool {
        url.scheme() == self.url.scheme()
            && url.host_str() == self.url.host_str()
            && url.port() == self.url.port()
            && url.path() == self.url.path()
    }
}

fn default_accounts() -> Vec<AccountSpec> {
    [("alice", "Alice"), ("bob", "Bob")]
        .into_iter()
        .map(|(id, label)| AccountSpec {
            id: id.into(),
            label: label.into(),
            config: BTreeMap::new(),
        })
        .collect()
}

impl Profile {
    fn base(name: String, kind: Kind, apis: Vec<Api>) -> Profile {
        Profile {
            name,
            kind,
            apis,
            client_auth: ClientAuth::Basic,
            pkce: false,
            refresh: Some(false),
            ttl: Some(DEFAULT_TTL),
            retired: 0,
            accounts: default_accounts(),
            dead: DeadStyle::Status401,
            fixed: Vec::new(),
            mcp_sessions: false,
            identify_tool: None,
        }
    }

    /// A vendor that behaves as `def` says: its authorize, token and revoke
    /// URLs, base URL and allowed hosts (placeholders filled per account),
    /// API auth style, token path, `token_config`, identify request and
    /// pointers, required headers, app install, form credential, or catalog
    /// MCP server (at `api.base_url` + `api.mcp_endpoint`, letting clients in
    /// by CIMD; see [`Profile::mcp_registration`]). Two accounts, `alice`
    /// and `bob`. Errors on a definition it can't play.
    ///
    /// `def` must be resolved ([`crate::defs::resolve`]): an alias's
    /// inherited sections filled in. An alias that inherits its `connect`
    /// shares its parent's OAuth app, so it is played by its parent's vendor
    /// ([`Profile::serving_alias`]), not by a profile of its own.
    ///
    /// Defaults: OAuth clients authenticate with HTTP Basic; refresh tokens
    /// are issued and reusable; access tokens live an hour (client
    /// credentials and installation tokens too); PKCE as the definition
    /// says. Tune with the builder methods.
    pub fn from_def(def: &ProviderDef) -> std::result::Result<Profile, String> {
        let at = |what: &str, e: String| format!("{}: {what}: {e}", def.id.0);
        let unresolved = |what: &str| at(what, "missing (resolve the alias first)".into());
        let connect = def.connect.as_ref().ok_or_else(|| unresolved("connect"))?;
        let api_def = def.api.as_ref().ok_or_else(|| unresolved("api"))?;
        let identify_def = def
            .identify
            .as_ref()
            .ok_or_else(|| unresolved("identify"))?;
        if let ConnectDef::McpOauth { scopes, params } = connect {
            let (host, path) = mcp_server(api_def).map_err(|e| at("api", e))?;
            let mut p =
                Profile::mcp_at(&host, path, McpRegistration::Cimd).map_err(|e| at("api", e))?;
            p.name = def.id.0.clone();
            if let Kind::Mcp(m) = &mut p.kind {
                // Macro Connect sent the server URL as `url` serializes it.
                m.url_resource = true;
                m.ask_first = m
                    .host
                    .vars()
                    .map(|name| FieldSpec {
                        name: name.to_owned(),
                        secret: false,
                        config: true,
                        pattern: None,
                    })
                    .collect();
                for scope in scopes {
                    if !m.scopes.contains(&scope.0) {
                        m.scopes.push(scope.0.clone());
                    }
                }
                m.required_scopes = scopes.iter().map(|s| s.0.clone()).collect();
                m.params = params.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            }
            p.identify_tool = super::mcp::IdentifyToolSpec::of(identify_def);
            return Ok(p);
        }
        if api_def.mcp_endpoint.is_some() && !matches!(connect, ConnectDef::Oauth2Code { .. }) {
            return Err(at(
                "api.mcp_endpoint",
                "the fake vendor serves an MCP endpoint only for connect `mcp_oauth` or `oauth2_code`"
                    .into(),
            ));
        }
        let api = api(api_def, identify_def).map_err(|e| at("api", e))?;
        let url = |what: &str, s: &str| UrlPattern::parse(s).map_err(|e| at(what, e));
        let kind = match connect {
            ConnectDef::Oauth2Code {
                authorize_url,
                token_url,
                scopes: _,
                pkce: _,
                params,
                ask_first,
                token_path,
                token_config,
                revoke_url,
            } => {
                let authorize = url("connect.authorize_url", authorize_url)?;
                let mut required = authorize.query.clone();
                required.extend(params.iter().map(|(k, v)| (k.clone(), v.clone())));
                let token_path: Vec<String> = token_path
                    .as_deref()
                    .map(|p| p.split('.').map(str::to_owned).collect())
                    .unwrap_or_default();
                if token_path.iter().any(String::is_empty) {
                    return Err(at("connect.token_path", "empty segment".into()));
                }
                let revoker = def.hooks.get("revoker").map(String::as_str);
                let revoke = match revoker {
                    Some("revoke_never") => None,
                    Some("github_revoke") => Some(url("hooks.revoker", GITHUB_REVOKE)?),
                    _ => revoke_url
                        .as_deref()
                        .map(|r| url("connect.revoke_url", r))
                        .transpose()?,
                };
                let json_token = matches!(
                    def.hooks.get("token_request").map(String::as_str),
                    Some("json_basic_token" | "json_post_token")
                );
                let revoke_method = if matches!(revoker, Some("meta_revoke" | "github_revoke")) {
                    http::Method::DELETE
                } else {
                    http::Method::POST
                };
                Kind::OAuth(OAuth {
                    token: url("connect.token_url", token_url)?,
                    revoke,
                    json_token,
                    revoke_method,
                    authorize,
                    params: required,
                    ask_first: ask_first.iter().map(FieldSpec::from).collect(),
                    token_path,
                    token_config: token_config
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                })
            }
            ConnectDef::AppInstall {
                install_url,
                token_url,
                user_token_url,
                installations_url,
            } => Kind::App(App {
                install: url("connect.install_url", install_url)?,
                token: url("connect.token_url", token_url)?,
                user_token: url(
                    "connect.user_token_url",
                    user_token_url.as_deref().unwrap_or(GITHUB_USER_TOKEN),
                )?,
                installations: url(
                    "connect.installations_url",
                    installations_url.as_deref().unwrap_or(GITHUB_INSTALLATIONS),
                )?,
            }),
            ConnectDef::Form { fields, credential } => {
                let fields: Vec<FieldSpec> = fields.iter().map(FieldSpec::from).collect();
                let has = |n: &str| fields.iter().any(|f| f.name == n);
                let credential = match credential {
                    FormCredential::Key => {
                        let keys: Vec<&FieldSpec> = fields.iter().filter(|f| !f.config).collect();
                        let [key] = keys.as_slice() else {
                            return Err(at(
                                "connect.fields",
                                "a key form needs exactly one field that is not config".into(),
                            ));
                        };
                        FormCred::Key(key.name.clone())
                    }
                    FormCredential::Basic if has("username") && has("password") => FormCred::Basic,
                    FormCredential::Basic => {
                        return Err(at(
                            "connect.fields",
                            "basic needs `username` and `password`".into(),
                        ));
                    }
                    FormCredential::ClientCredentials { token_url }
                        if has("client_id") && has("client_secret") =>
                    {
                        FormCred::ClientCredentials(url("connect.credential.token_url", token_url)?)
                    }
                    FormCredential::ClientCredentials { .. } => {
                        return Err(at(
                            "connect.fields",
                            "client credentials need `client_id` and `client_secret`".into(),
                        ));
                    }
                    FormCredential::SigningSecret => {
                        return Err(at(
                            "connect.credential",
                            "the fake vendor can't verify SigV4 signing secrets".into(),
                        ));
                    }
                };
                Kind::Form(Form { fields, credential })
            }
            ConnectDef::McpOauth { .. } => unreachable!("handled above"),
        };
        carries(&api.auth, Shape::of(&kind)).map_err(|e| at("api.auth", e))?;
        let mut p = Profile::base(def.id.0.clone(), kind, vec![api]);
        if api_def.mcp_endpoint.is_some() {
            p.identify_tool = super::mcp::IdentifyToolSpec::of(identify_def);
        }
        match (connect, &p.kind) {
            (ConnectDef::Oauth2Code { pkce, .. }, _) => p.pkce = *pkce,
            (_, Kind::Form(f)) if !matches!(f.credential, FormCred::ClientCredentials(_)) => {
                p.refresh = None;
                p.ttl = None;
            }
            _ => p.refresh = None,
        }
        if def.hooks.get("classify").map(String::as_str) == Some("slack_ok_false") {
            p.dead = DeadStyle::SlackOkFalse;
        }
        // Atlassian's JSON token requests carry the client in the body.
        if def.hooks.get("token_request").map(String::as_str) == Some("json_post_token") {
            p.client_auth = ClientAuth::Post;
        }
        Ok(p)
    }

    /// Also serves `alias`'s API: `alias` is a resolved definition
    /// ([`crate::defs::resolve`]) that inherits its `connect` from the
    /// definition this profile plays. An alias shares its parent's OAuth
    /// app, so the parent's vendor answers its calls, under the alias's own
    /// base URL and allowed hosts, with its auth style, required headers and
    /// identify request. The vendor keeps its own name. Errors on an API the
    /// vendor can't play (an MCP endpoint, an auth style that can't carry
    /// the vendor's credential) or a vendor without an API of its own.
    pub fn serving_alias(mut self, alias: &ProviderDef) -> std::result::Result<Profile, String> {
        let at = |what: &str, e: String| format!("{}: {what}: {e}", alias.id.0);
        if matches!(self.kind, Kind::Mcp(_) | Kind::Site) {
            return Err(at(
                "alias",
                format!("vendor {} has no API an alias could share", self.name),
            ));
        }
        let unresolved = |what: &str| at(what, "missing (resolve the alias first)".into());
        let api_def = alias.api.as_ref().ok_or_else(|| unresolved("api"))?;
        let identify_def = alias
            .identify
            .as_ref()
            .ok_or_else(|| unresolved("identify"))?;
        if api_def.mcp_endpoint.is_some() && !matches!(self.kind, Kind::OAuth(_)) {
            return Err(at(
                "api.mcp_endpoint",
                "the fake vendor serves an alias's MCP endpoint only on an OAuth code app".into(),
            ));
        }
        let api = api(api_def, identify_def).map_err(|e| at("api", e))?;
        carries(&api.auth, Shape::of(&self.kind)).map_err(|e| at("api.auth", e))?;
        self.apis.push(api);
        Ok(self)
    }

    /// For an MCP server: how its authorization server lets clients in. A
    /// catalog MCP server ([`Profile::from_def`]) takes CIMD by default.
    /// No effect on other vendors.
    pub fn mcp_registration(mut self, registration: McpRegistration) -> Self {
        if let Kind::Mcp(m) = &mut self.kind {
            m.registration = registration;
        }
        self
    }

    /// For an MCP server: whether its authorization server offers
    /// revocation (on by default; off, its metadata names no
    /// `revocation_endpoint` and `/revoke` is 404, as Airtable's and
    /// Calendly's). No effect on other vendors.
    pub fn mcp_revocation(mut self, on: bool) -> Self {
        if let Kind::Mcp(m) = &mut self.kind {
            m.revocation = on;
        }
        self
    }

    /// Adds the APIs `other` serves that this profile doesn't (by base URL):
    /// one vendor for a definition and the aliases sharing its app.
    pub(crate) fn absorb(&mut self, other: &Profile) {
        for api in &other.apis {
            if !self.apis.iter().any(|a| a.base_url == api.base_url) {
                self.apis.push(api.clone());
            }
        }
    }

    /// An MCP server at `server_url` (protected-resource metadata, JSON-RPC
    /// at the URL, `WWW-Authenticate` challenges) with its own authorization
    /// server (metadata, PKCE, `resource`, `iss`, rotating refresh), letting
    /// clients in by `registration`.
    ///
    /// The authorization server's issuer is `https://auth.<server host>`;
    /// its endpoints are `/authorize`, `/token`, `/register` (DCR only) and
    /// `/revoke`. Scopes are `mcp:read` (what a 401 asks for) and `mcp:write`.
    pub fn mcp(server_url: &Url, registration: McpRegistration) -> Profile {
        let host = server_url.host_str().unwrap_or_default();
        Profile::mcp_at(host, server_url.path().to_owned(), registration)
            .unwrap_or_else(|e| panic!("{server_url}: {e}"))
    }

    /// An MCP server at `host` + `path`. A host with a placeholder is one
    /// server per account; the authorization server is
    /// `https://auth.<host without its placeholder labels>`.
    fn mcp_at(host: &str, path: String, registration: McpRegistration) -> Result<Profile, String> {
        let fixed: Vec<&str> = host.split('.').filter(|l| !l.contains('{')).collect();
        let mcp = Mcp {
            issuer: format!("https://auth.{}", fixed.join(".")),
            host: HostPattern::parse(host)?,
            path,
            url_resource: false,
            registration,
            id_token: false,
            userinfo: false,
            revocation: true,
            scopes: vec!["mcp:read".into(), "mcp:write".into()],
            required_scopes: Vec::new(),
            params: Vec::new(),
            ask_first: Vec::new(),
        };
        let mut p = Profile::base(host.to_owned(), Kind::Mcp(mcp), Vec::new());
        p.client_auth = ClientAuth::None;
        p.pkce = true;
        p.refresh = Some(true);
        Ok(p)
    }

    /// A vendor with no sign-in at all, only the answers given with
    /// [`Profile::serve`]: for transport tests.
    pub fn site(name: &str) -> Profile {
        let mut p = Profile::base(name.to_owned(), Kind::Site, Vec::new());
        p.refresh = None;
        p.ttl = None;
        p.accounts = Vec::new();
        p
    }

    /// Answers every request to `url` (any method, any query, no credential
    /// needed) with `status`, `headers` and `body`, ahead of everything else
    /// the vendor serves there.
    pub fn serve(
        mut self,
        url: &Url,
        status: u16,
        headers: &[(&str, &str)],
        body: impl Into<Bytes>,
    ) -> Self {
        self.fixed.push(Fixed {
            url: url.clone(),
            status,
            headers: headers
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            body: body.into(),
        });
        self
    }

    /// Sets the config value (a shop, a subdomain, an installation ID) that
    /// `account` has for `key`, instead of the generated one
    /// (`<account>-<key>`, or a number for `installation_id`).
    pub fn account_config(mut self, account: &str, key: &str, value: &str) -> Self {
        if let Some(a) = self.accounts.iter_mut().find(|a| a.id == account) {
            a.config.insert(key.to_owned(), value.to_owned());
        }
        self
    }

    pub(super) fn add_account(&mut self, id: &str, label: &str) {
        match self.accounts.iter_mut().find(|a| a.id == id) {
            Some(a) => label.clone_into(&mut a.label),
            None => self.accounts.push(AccountSpec {
                id: id.to_owned(),
                label: label.to_owned(),
                config: BTreeMap::new(),
            }),
        }
    }

    /// Every host pattern the vendor answers on.
    pub(super) fn host_patterns(&self) -> Vec<HostPattern> {
        let mut out: Vec<HostPattern> = Vec::new();
        match &self.kind {
            Kind::OAuth(o) => {
                out.push(o.authorize.host.clone());
                out.push(o.token.host.clone());
                out.extend(o.revoke.iter().map(|r| r.host.clone()));
            }
            Kind::App(a) => {
                for u in [&a.install, &a.token, &a.user_token, &a.installations] {
                    out.push(u.host.clone());
                }
            }
            Kind::Form(f) => {
                if let FormCred::ClientCredentials(t) = &f.credential {
                    out.push(t.host.clone());
                }
            }
            Kind::Mcp(m) => {
                out.push(m.host.clone());
                out.extend(m.issuer_host().and_then(|h| HostPattern::parse(&h).ok()));
            }
            Kind::Site => {}
        }
        for api in &self.apis {
            out.push(api.host.clone());
            out.extend(api.allowed.iter().cloned());
        }
        out.extend(
            self.fixed
                .iter()
                .filter_map(|f| f.url.host_str())
                .filter_map(|h| HostPattern::parse(h).ok()),
        );
        out
    }

    /// Every config key an account needs a value for, with the pattern its
    /// value must match where a field gives one.
    pub(super) fn config_keys(&self) -> BTreeMap<String, Option<String>> {
        let mut keys: BTreeMap<String, Option<String>> = BTreeMap::new();
        let mut add = |k: &str| {
            keys.entry(k.to_owned()).or_insert(None);
        };
        match &self.kind {
            Kind::OAuth(o) => {
                for u in [&o.authorize, &o.token] {
                    u.vars().for_each(&mut add);
                }
                // GitHub's revoke path names the client, not an account value.
                if let Some(r) = &o.revoke {
                    r.vars().filter(|v| *v != "client_id").for_each(&mut add);
                }
                o.token_config.iter().for_each(|(k, _)| add(k));
            }
            Kind::App(a) => {
                for u in [&a.install, &a.token, &a.user_token, &a.installations] {
                    u.vars().for_each(&mut add);
                }
                add("installation_id");
            }
            Kind::Form(f) => {
                if let FormCred::ClientCredentials(t) = &f.credential {
                    t.vars().for_each(&mut add);
                }
            }
            Kind::Mcp(m) => m.host.vars().for_each(&mut add),
            Kind::Site => {}
        }
        for api in &self.apis {
            api.host.vars().for_each(&mut add);
            api.base.vars().for_each(&mut add);
            api.allowed
                .iter()
                .flat_map(HostPattern::vars)
                .for_each(&mut add);
            if let Some(id) = &api.identify {
                id.config.iter().for_each(|(k, _)| add(k));
            }
        }
        for f in self.fields().iter().filter(|f| f.config) {
            keys.insert(f.name.clone(), f.pattern.clone());
        }
        keys
    }

    /// The fields the user types: a form's, or OAuth's `ask_first`.
    pub(super) fn fields(&self) -> &[FieldSpec] {
        match &self.kind {
            Kind::OAuth(o) => &o.ask_first,
            Kind::Form(f) => &f.fields,
            Kind::Mcp(m) => &m.ask_first,
            _ => &[],
        }
    }
}

/// The credential shape a connect kind makes, to check the API can carry it.
#[derive(Clone, Copy)]
enum Shape {
    Token,
    Key,
    Basic,
}

impl Shape {
    fn of(kind: &Kind) -> Shape {
        match kind {
            Kind::Form(Form {
                credential: FormCred::Key(_),
                ..
            }) => Shape::Key,
            Kind::Form(Form {
                credential: FormCred::Basic,
                ..
            }) => Shape::Basic,
            _ => Shape::Token,
        }
    }
}

/// Whether an API with `auth` can carry a credential of `shape`.
fn carries(auth: &ApiAuth, shape: Shape) -> Result<(), String> {
    match (auth, shape) {
        (ApiAuth::Basic, Shape::Token) => Err("basic can't carry a token".into()),
        (ApiAuth::Basic, Shape::Basic | Shape::Key) => Ok(()),
        (_, Shape::Basic) => Err("a username and password need basic auth".into()),
        _ => Ok(()),
    }
}

/// A catalog MCP server's URL: `base_url` + `mcp_endpoint`, a fixed https
/// URL. The fake server takes only a Bearer token at that one endpoint.
fn mcp_server(api: &ApiDef) -> Result<(String, String), String> {
    let endpoint = api
        .mcp_endpoint
        .as_deref()
        .ok_or("connect `mcp_oauth` needs `mcp_endpoint`, the MCP endpoint's path")?;
    if !endpoint.starts_with('/') {
        return Err(format!("mcp_endpoint `{endpoint}` must start with /"));
    }
    if !api.allowed_hosts.is_empty() || !api.headers.is_empty() {
        return Err("the fake MCP server takes no allowed_hosts or required headers".into());
    }
    if !matches!(api.auth, AuthDef::Bearer) {
        return Err("an MCP server takes a Bearer token".into());
    }
    let joined = format!("{}{endpoint}", api.base_url.trim_end_matches('/'));
    let rest = joined
        .strip_prefix("https://")
        .ok_or_else(|| format!("`{joined}` is not https"))?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    if path.contains(['{', '}', '?', '#']) {
        return Err(format!(
            "the fake vendor plays an MCP server with placeholders only in its host, not `{joined}`"
        ));
    }
    HostPattern::parse(host).map_err(|e| format!("`{joined}`: {e}"))?;
    // The path as `url` normalizes it.
    let path = Url::parse(&format!("https://example.com/{path}"))
        .map_err(|e| format!("`{joined}`: {e}"))?
        .path()
        .to_owned();
    Ok((host.to_owned(), path))
}

/// One API to serve, from a definition's `api` and `identify`.
fn api(d: &ApiDef, id: &IdentifyDef) -> Result<Api, String> {
    let base = UrlPattern::parse_base(&d.base_url).map_err(|e| format!("base_url: {e}"))?;
    let allowed = d
        .allowed_hosts
        .iter()
        .map(|h| HostPattern::parse(h).map_err(|e| format!("allowed_hosts: {e}")))
        .collect::<Result<Vec<_>, _>>()?;
    let auth = match &d.auth {
        AuthDef::Bearer => ApiAuth::Bearer,
        AuthDef::Header { name, template } => {
            let (prefix, suffix) = template
                .split_once("{token}")
                .ok_or_else(|| format!("header template `{template}` has no {{token}}"))?;
            ApiAuth::Header {
                name: name.clone(),
                prefix: prefix.to_owned(),
                suffix: suffix.to_owned(),
            }
        }
        AuthDef::Query { name } => ApiAuth::Query(name.clone()),
        AuthDef::Basic => ApiAuth::Basic,
        AuthDef::Sigv4 { .. } => return Err("the fake vendor can't verify SigV4".into()),
    };
    Ok(Api {
        base_url: d.base_url.clone(),
        host: base.host,
        base: base.path,
        allowed,
        auth,
        headers: d
            .headers
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        // An MCP server answers `server/discover` instead of an identify request.
        identify: match d.mcp_endpoint {
            Some(_) => None,
            None => Some(identify(id)?),
        },
        mcp_endpoint: d.mcp_endpoint.clone(),
    })
}

fn identify(d: &IdentifyDef) -> Result<Identify, String> {
    let bad = || {
        format!(
            "identify.request `{}` must be `GET /path` or `POST /path`",
            d.request
        )
    };
    let (method, target) = d.request.split_once(' ').ok_or_else(bad)?;
    let method = match method {
        "GET" => http::Method::GET,
        "POST" => http::Method::POST,
        _ => return Err(bad()),
    };
    let path = target.split('?').next().unwrap_or_default();
    Ok(Identify {
        method,
        path: PathPattern::parse(path).map_err(|e| format!("identify.request: {e}"))?,
        account_id: d.account_id.clone(),
        label: d.label.clone(),
        config: d
            .config
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    })
}

/// The value `account` (at `index`) has for config key `key`: the test's
/// choice, else the first of a few candidates that fits the field's pattern.
pub(super) fn config_value(
    index: usize,
    account: &AccountSpec,
    key: &str,
    pattern: Option<&str>,
) -> String {
    if let Some(v) = account.config.get(key) {
        return v.clone();
    }
    let number = (FIRST_INSTALLATION + index).to_string();
    let label = format!("{}-{}", account.id, key.replace('_', "-")).to_ascii_lowercase();
    let candidates = if key == "installation_id" {
        vec![number]
    } else {
        let compact: String = label.chars().filter(char::is_ascii_alphanumeric).collect();
        vec![label, account.id.clone(), compact, number]
    };
    match pattern.and_then(|p| Regex::new(&format!("^(?:{p})$")).ok()) {
        Some(re) => candidates
            .iter()
            .find(|c| re.is_match(c))
            .unwrap_or(&candidates[0])
            .clone(),
        None => candidates[0].clone(),
    }
}

/// The non-secret value `account` types into a field that isn't config.
pub(super) fn typed_value(account: &AccountSpec, field: &FieldSpec) -> String {
    match field.name.as_str() {
        "username" => account.id.clone(),
        name => format!("{}-{}", account.id, name.replace('_', "-")),
    }
}

/// The names of `fields` whose values are secrets the vendor mints: secret
/// fields, plus whatever field holds the credential itself.
pub(super) fn minted_fields(form: Option<&Form>, fields: &[FieldSpec]) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = fields
        .iter()
        .filter(|f| f.secret)
        .map(|f| f.name.clone())
        .collect();
    match form.map(|f| &f.credential) {
        Some(FormCred::Key(k)) => {
            out.insert(k.clone());
        }
        Some(FormCred::Basic) => {
            out.insert("password".into());
        }
        Some(FormCred::ClientCredentials(_)) => {
            out.insert("client_secret".into());
        }
        None => {}
    }
    out
}
