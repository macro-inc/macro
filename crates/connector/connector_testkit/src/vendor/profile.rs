//! What a vendor is: built from a definition, for an MCP server, or as a
//! plain site, then tuned with the builder methods on [`Profile`].

use std::collections::{BTreeMap, BTreeSet};

use bytes::Bytes;
use connector_core::model::ClientAuth;
use connector_core::provider_def::{
    AuthDef, ConnectDef, FieldDef, FormCredential, IdentifyDef, ProviderDef,
};
use regex::Regex;
use url::Url;

use super::template::{HostPattern, PathPattern, UrlPattern};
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
}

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
    /// The server URL, which is also the protected resource.
    pub(super) server: Url,
    /// `server` as text, exactly as the resource metadata writes it.
    pub(super) resource: String,
    /// The authorization server's issuer, e.g. `https://auth.mcp.example.com`.
    pub(super) issuer: String,
    pub(super) registration: McpRegistration,
    /// `scopes_supported`; the first is the one a 401 challenges for.
    pub(super) scopes: Vec<String>,
}

impl Mcp {
    /// The protected resource metadata URL (RFC 9728 §3.1, path inserted).
    pub(super) fn resource_metadata_url(&self) -> String {
        let path = self.server.path().trim_end_matches('/');
        format!(
            "{}/.well-known/oauth-protected-resource{path}",
            self.server.origin().ascii_serialization()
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

/// The API, as `api` in a definition says.
#[derive(Clone, Debug)]
pub(super) struct Api {
    pub(super) hosts: Vec<HostPattern>,
    pub(super) base: PathPattern,
    pub(super) auth: ApiAuth,
    /// Headers every call must carry with exactly this value.
    pub(super) headers: Vec<(String, String)>,
    pub(super) identify: Option<Identify>,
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
    fn base(name: String, kind: Kind, api: Option<Api>) -> Profile {
        Profile {
            name,
            kind,
            api,
            client_auth: ClientAuth::Basic,
            pkce: false,
            refresh: Some(false),
            ttl: Some(DEFAULT_TTL),
            retired: 0,
            accounts: default_accounts(),
            dead: DeadStyle::Status401,
            fixed: Vec::new(),
        }
    }

    /// A vendor that behaves as `def` says: its authorize, token and revoke
    /// URLs, hosts (placeholders filled per account), API auth style, token
    /// path, `token_config`, identify request and pointers, required headers,
    /// app install, form credential, or catalog MCP server. Two accounts,
    /// `alice` and `bob`. Errors on a definition it can't play.
    ///
    /// Defaults: OAuth clients authenticate with HTTP Basic; refresh tokens
    /// are issued and reusable; access tokens live an hour (client
    /// credentials and installation tokens too); PKCE as the definition
    /// says. Tune with the builder methods.
    pub fn from_def(def: &ProviderDef) -> std::result::Result<Profile, String> {
        let at = |what: &str, e: String| format!("{}: {what}: {e}", def.id.0);
        if let ConnectDef::McpOauth { server_url } = &def.connect {
            let server =
                Url::parse(server_url).map_err(|e| at("connect.server_url", e.to_string()))?;
            if server.scheme() != "https" {
                return Err(at("connect.server_url", "not https".into()));
            }
            let mut p = Profile::mcp(&server, McpRegistration::Both);
            p.name = def.id.0.clone();
            return Ok(p);
        }
        let api = api(def).map_err(|e| at("api", e))?;
        let url = |what: &str, s: &str| UrlPattern::parse(s).map_err(|e| at(what, e));
        let (kind, shape) = match &def.connect {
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
                let oauth = OAuth {
                    token: url("connect.token_url", token_url)?,
                    revoke: revoke_url
                        .as_deref()
                        .map(|r| url("connect.revoke_url", r))
                        .transpose()?,
                    authorize,
                    params: required,
                    ask_first: ask_first.iter().map(FieldSpec::from).collect(),
                    token_path,
                    token_config: token_config
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                };
                (Kind::OAuth(oauth), Shape::Token)
            }
            ConnectDef::AppInstall {
                install_url,
                token_url,
                user_token_url,
                installations_url,
            } => {
                let app = App {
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
                };
                (Kind::App(app), Shape::Token)
            }
            ConnectDef::Form { fields, credential } => {
                let fields: Vec<FieldSpec> = fields.iter().map(FieldSpec::from).collect();
                let has = |n: &str| fields.iter().any(|f| f.name == n);
                let (credential, shape) = match credential {
                    FormCredential::Key => {
                        let keys: Vec<&FieldSpec> = fields.iter().filter(|f| !f.config).collect();
                        let [key] = keys.as_slice() else {
                            return Err(at(
                                "connect.fields",
                                "a key form needs exactly one field that is not config".into(),
                            ));
                        };
                        (FormCred::Key(key.name.clone()), Shape::Key)
                    }
                    FormCredential::Basic if has("username") && has("password") => {
                        (FormCred::Basic, Shape::Basic)
                    }
                    FormCredential::Basic => {
                        return Err(at(
                            "connect.fields",
                            "basic needs `username` and `password`".into(),
                        ));
                    }
                    FormCredential::ClientCredentials { token_url }
                        if has("client_id") && has("client_secret") =>
                    {
                        let token = url("connect.credential.token_url", token_url)?;
                        (FormCred::ClientCredentials(token), Shape::Token)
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
                (Kind::Form(Form { fields, credential }), shape)
            }
            ConnectDef::McpOauth { .. } => unreachable!("handled above"),
        };
        match (&api.auth, shape) {
            (ApiAuth::Basic, Shape::Basic | Shape::Key) => {}
            (ApiAuth::Basic, Shape::Token) => {
                return Err(at("api.auth", "basic can't carry a token".into()));
            }
            (_, Shape::Basic) => {
                return Err(at(
                    "api.auth",
                    "a username and password need basic auth".into(),
                ));
            }
            _ => {}
        }
        let mut p = Profile::base(def.id.0.clone(), kind, Some(api));
        match (&def.connect, &p.kind) {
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
        Ok(p)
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
        let host = server_url.host_str().unwrap_or_default().to_owned();
        let resource = if server_url.path() == "/" {
            server_url.origin().ascii_serialization()
        } else {
            server_url.as_str().to_owned()
        };
        let mcp = Mcp {
            server: server_url.clone(),
            resource,
            issuer: format!("https://auth.{host}"),
            registration,
            scopes: vec!["mcp:read".into(), "mcp:write".into()],
        };
        let mut p = Profile::base(host, Kind::Mcp(mcp), None);
        p.client_auth = ClientAuth::None;
        p.pkce = true;
        p.refresh = Some(true);
        p
    }

    /// A vendor with no sign-in at all, only the answers given with
    /// [`Profile::serve`]: for transport tests.
    pub fn site(name: &str) -> Profile {
        let mut p = Profile::base(name.to_owned(), Kind::Site, None);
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
                let hosts = [m.server.host_str().map(str::to_owned), m.issuer_host()];
                out.extend(
                    hosts
                        .into_iter()
                        .flatten()
                        .filter_map(|h| HostPattern::parse(&h).ok()),
                );
            }
            Kind::Site => {}
        }
        if let Some(api) = &self.api {
            out.extend(api.hosts.iter().cloned());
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
                for u in [Some(&o.authorize), Some(&o.token), o.revoke.as_ref()]
                    .into_iter()
                    .flatten()
                {
                    u.vars().for_each(&mut add);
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
            Kind::Mcp(_) | Kind::Site => {}
        }
        if let Some(api) = &self.api {
            api.hosts
                .iter()
                .flat_map(HostPattern::vars)
                .for_each(&mut add);
            api.base.vars().for_each(&mut add);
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

fn api(def: &ProviderDef) -> Result<Api, String> {
    let hosts = def
        .api
        .hosts
        .iter()
        .map(|h| HostPattern::parse(h))
        .collect::<Result<Vec<_>, _>>()?;
    if hosts.is_empty() {
        return Err("no hosts".into());
    }
    let auth = match &def.api.auth {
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
        hosts,
        base: PathPattern::parse_base(&def.api.base_path)?,
        auth,
        headers: def
            .api
            .headers
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        identify: Some(identify(&def.identify)?),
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
