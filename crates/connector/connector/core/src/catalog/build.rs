//! The builder: a resolved `ProviderDef` + `ProviderSecrets` + hooks →
//! `ProviderSpec`, or every problem with it.
//!
//! It checks the whole definition first and collects every problem, then
//! builds. The same code checks at startup (`DefinitionCatalog::check`) and
//! builds on use, so what passes the check is exactly what runs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use http::header::{HeaderMap, HeaderName, HeaderValue};
use regex::Regex;
use url::Url;

use super::call::{
    BasicSigner, BearerSigner, HeaderSigner, HostLock, QuerySigner, StandardClassify,
    TOKEN_PLACEHOLDER, WithHeaders,
};
use super::connect::{
    AppInstall, Field, FormMethod, FormShape, INSTALLATION_ID, OauthCode, ScopeJoin,
};
use super::github::{
    AppKey, AppRefresher, GITHUB_INSTALLATIONS_URL, GITHUB_USER_TOKEN_URL, Minter, OwnerCheck,
};
use super::hooks::{HookInput, Hooks, PARTS};
use super::identify::PointerIdentify;
use super::oauth::{ClientCredentialsGrant, RefreshToken, Rfc7009, TokenEndpoint, TokenStyle};
use super::sigv4::{REGION, Sigv4Signer};
use super::template::{UrlTemplate, ValueKind, is_host_name, is_name};
use crate::mcp::McpIdentify;
use crate::model::{
    ClientAuth, ClientSet, Provider, ProviderId, ProviderKind, ProviderSecrets, Scope, ScopeInfo,
};
use crate::ports::outbound::Clock;
use crate::provider::{
    Classify, ConnectMethod, Endpoints, Identify, ProviderSpec, Refresher, Revoker, Signer,
};
use crate::provider_def::{ApiDef, AuthDef, ConnectDef, FieldDef, FormCredential, ProviderDef};

/// Provider secret keys of a GitHub App.
pub(crate) const APP_ID_KEY: &str = "app_id";
pub(crate) const APP_PRIVATE_KEY: &str = "private_key";

/// Authorize parameters the service sets; a definition may not.
const RESERVED_PARAMS: [&str; 7] = [
    "response_type",
    "client_id",
    "redirect_uri",
    "state",
    "scope",
    "code_challenge",
    "code_challenge_method",
];

/// Headers a fixed `api.headers` entry may not set.
const FORBIDDEN_HEADERS: [&str; 5] = [
    "authorization",
    "proxy-authorization",
    "cookie",
    "host",
    "content-length",
];

// =====================================================================
// Problems, collected
// =====================================================================

/// One problem with one definition, and where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Problem {
    pub(crate) provider: String,
    /// Where in the definition, dotted as the file spells it, e.g. `api.base_url`.
    pub(crate) at: String,
    pub(crate) problem: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}: {}", self.provider, self.at, self.problem)
    }
}

pub(crate) struct Problems {
    provider: String,
    pub(crate) list: Vec<Problem>,
}

impl Problems {
    pub(crate) fn new(provider: &str) -> Self {
        Problems {
            provider: provider.into(),
            list: vec![],
        }
    }

    pub(crate) fn add(&mut self, at: impl Into<String>, problem: impl Into<String>) {
        self.list.push(Problem {
            provider: self.provider.clone(),
            at: at.into(),
            problem: problem.into(),
        });
    }

    fn url(&mut self, at: &str, s: &str) -> Option<UrlTemplate> {
        UrlTemplate::parse(s).map_err(|p| self.add(at, p)).ok()
    }

    /// Every placeholder in `vars` must be in `have`.
    fn provided<'a>(
        &mut self,
        at: &str,
        vars: impl Iterator<Item = &'a str>,
        have: &BTreeSet<String>,
        from: &str,
    ) {
        for v in vars {
            if !have.contains(v) {
                self.add(at, format!("nothing provides `{{{v}}}` ({from})"));
            }
        }
    }

    fn done(self) -> std::result::Result<(), Vec<Problem>> {
        if self.list.is_empty() {
            Ok(())
        } else {
            Err(self.list)
        }
    }
}

// =====================================================================
// What a definition provides
// =====================================================================

/// The credential shapes, to match a connect method with a signer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Token,
    Key,
    Basic,
    SigningSecret,
}

fn shape(c: &ConnectDef) -> Shape {
    match c {
        ConnectDef::Form {
            credential: FormCredential::Key,
            ..
        } => Shape::Key,
        ConnectDef::Form {
            credential: FormCredential::Basic,
            ..
        } => Shape::Basic,
        ConnectDef::Form {
            credential: FormCredential::SigningSecret,
            ..
        } => Shape::SigningSecret,
        _ => Shape::Token,
    }
}

fn accepts(a: &AuthDef) -> &'static [Shape] {
    match a {
        AuthDef::Bearer | AuthDef::Header { .. } | AuthDef::Query { .. } => {
            &[Shape::Token, Shape::Key]
        }
        AuthDef::Basic => &[Shape::Basic, Shape::Key],
        AuthDef::Sigv4 { .. } => &[Shape::SigningSecret],
    }
}

/// Config keys a connection has once its connect method finishes. Base URLs
/// may use only these, because identify already calls through them.
fn connect_keys(connect: &ConnectDef) -> BTreeSet<String> {
    let names = |fs: &[FieldDef]| {
        fs.iter()
            .filter(|f| f.config)
            .map(|f| f.name.clone())
            .collect::<BTreeSet<_>>()
    };
    match connect {
        ConnectDef::Oauth2Code {
            ask_first,
            token_config,
            ..
        } => {
            let mut k = names(ask_first);
            k.extend(token_config.keys().cloned());
            k
        }
        ConnectDef::AppInstall { .. } => BTreeSet::from([INSTALLATION_ID.to_owned()]),
        ConnectDef::Form { fields, .. } => names(fields),
        ConnectDef::McpOauth { .. } => BTreeSet::new(),
    }
}

/// The strictest pattern each placeholder needs, from every place it is used.
fn kinds(def: &ProviderDef) -> BTreeMap<String, ValueKind> {
    let mut k: BTreeMap<String, ValueKind> = BTreeMap::new();
    let mut put = |name: &str, kind: ValueKind| {
        let e = k.entry(name.to_owned()).or_insert(kind);
        *e = (*e).min(kind);
    };
    let mut urls: Vec<&str> = vec![];
    match &def.connect {
        Some(ConnectDef::Oauth2Code {
            authorize_url,
            token_url,
            revoke_url,
            ..
        }) => {
            urls.extend([authorize_url.as_str(), token_url.as_str()]);
            urls.extend(revoke_url.as_deref());
        }
        Some(ConnectDef::AppInstall {
            install_url,
            token_url,
            ..
        }) => urls.extend([install_url.as_str(), token_url.as_str()]),
        Some(ConnectDef::Form {
            credential: FormCredential::ClientCredentials { token_url },
            ..
        }) => urls.push(token_url),
        _ => {}
    }
    for t in urls.into_iter().filter_map(|u| UrlTemplate::parse(u).ok()) {
        t.host.vars().for_each(|v| put(v, ValueKind::Label));
        t.path.vars().for_each(|v| put(v, ValueKind::Segment));
    }
    if let Some(t) = def
        .api
        .as_ref()
        .and_then(|a| UrlTemplate::parse_base(&a.base_url).ok())
    {
        t.host.vars().for_each(|v| put(v, ValueKind::Label));
        t.path.vars().for_each(|v| put(v, ValueKind::Segment));
    }
    if matches!(
        def.api.as_ref().map(|a| &a.auth),
        Some(AuthDef::Sigv4 { .. })
    ) {
        put(REGION, ValueKind::Label);
    }
    if matches!(def.connect, Some(ConnectDef::AppInstall { .. })) {
        put(INSTALLATION_ID, ValueKind::Numeric);
    }
    k
}

fn kind_of(kinds: &BTreeMap<String, ValueKind>, name: &str) -> ValueKind {
    kinds.get(name).copied().unwrap_or(ValueKind::Text)
}

fn check_fields(
    at: &str,
    fields: &[FieldDef],
    kinds: &BTreeMap<String, ValueKind>,
    e: &mut Problems,
) -> Vec<Field> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (i, f) in fields.iter().enumerate() {
        let at = format!("{at}[{i}]");
        if !is_name(&f.name) {
            e.add(&at, format!("bad field name `{}`", f.name));
        }
        if !seen.insert(&f.name) {
            e.add(&at, format!("`{}` appears twice", f.name));
        }
        if f.secret && f.config {
            e.add(
                &at,
                "a secret field cannot be saved in config, which is not secret",
            );
        }
        if f.label.trim().is_empty() {
            e.add(&at, "needs a label");
        }
        let pattern = f.pattern.as_deref().and_then(|p| {
            Regex::new(p)
                .map_err(|err| e.add(format!("{at}.pattern"), format!("not a regex: {err}")))
                .ok()
        });
        out.push(Field {
            def: f.clone(),
            kind: kind_of(kinds, &f.name),
            pattern,
        });
    }
    out
}

fn check_scopes(at: &str, scopes: &[Scope], e: &mut Problems) {
    for (i, s) in scopes.iter().enumerate() {
        if s.0.is_empty() || s.0.contains(char::is_whitespace) {
            e.add(
                format!("{at}[{i}]"),
                "a scope may not be empty or contain spaces",
            );
        }
    }
}

fn check_params(at: &str, params: &BTreeMap<String, String>, e: &mut Problems) {
    for k in params
        .keys()
        .filter(|k| RESERVED_PARAMS.contains(&k.as_str()))
    {
        e.add(
            format!("{at}.{k}"),
            "set by the service; a definition may not override it",
        );
    }
}

fn check_secret_clients(
    at: &str,
    secrets: &ProviderSecrets,
    e: &mut Problems,
) -> Option<ClientSet> {
    let Some(clients) = &secrets.clients else {
        e.add(at, "missing provider secret: the OAuth clients");
        return None;
    };
    let mut ok = true;
    for c in std::iter::once(&clients.current).chain(clients.retired.iter()) {
        let has_secret = c.secret.as_ref().is_some_and(|s| !s.0.is_empty());
        if c.id.0.is_empty() || (c.auth != ClientAuth::None && !has_secret) {
            e.add(
                at,
                format!("OAuth client `{}` needs an ID and a secret", c.id.0),
            );
            ok = false;
        }
    }
    ok.then(|| clients.clone())
}

fn check_secret_key(secrets: &ProviderSecrets, name: &str, e: &mut Problems) -> Option<String> {
    match secrets.keys.get(name) {
        Some(s) if !s.0.is_empty() => Some(s.0.clone()),
        _ => {
            e.add(format!("secrets.{name}"), "missing provider secret");
            None
        }
    }
}

// =====================================================================
// The catalog view
// =====================================================================

/// What `list` shows for a resolved definition. Needs no secrets.
pub(crate) fn info(def: &ProviderDef) -> Provider {
    let kind = if def.api.as_ref().is_some_and(|a| a.mcp_endpoint.is_some()) {
        ProviderKind::Mcp
    } else {
        ProviderKind::Api
    };
    let defaults: &[Scope] = match &def.connect {
        Some(ConnectDef::Oauth2Code { scopes, .. }) | Some(ConnectDef::McpOauth { scopes, .. }) => {
            scopes
        }
        _ => &[],
    };
    // Only the defaults: `begin` asks for these when the caller names none,
    // so a described optional scope must never join them.
    let scopes: Vec<Scope> = defaults.to_vec();
    Provider {
        id: def.id.clone(),
        name: def.name.clone(),
        kind,
        icon_url: def.icon_url.as_deref().and_then(|u| Url::parse(u).ok()),
        scopes: scopes
            .into_iter()
            .map(|scope| ScopeInfo {
                description: def
                    .scope_descriptions
                    .get(&scope.0)
                    .cloned()
                    .unwrap_or_else(|| scope.0.clone()),
                scope,
            })
            .collect(),
    }
}

// =====================================================================
// The builder
// =====================================================================

/// The parts every provider has whatever its connect: what the catalog
/// shows, and how calls are routed, signed and read. MCP builds the rest of
/// an `mcp_oauth` provider around them.
pub struct ApiParts {
    pub info: Provider,
    pub identify: Box<dyn Identify>,
    pub endpoints: Box<dyn Endpoints>,
    pub signer: Box<dyn Signer>,
    pub classify: Box<dyn Classify>,
    /// A `revoker` hook's part, for an `mcp_oauth` provider whose
    /// authorization server can't revoke its grants (`revoke_never`);
    /// `None` keeps MCP's own revoker.
    pub revoker: Option<Box<dyn Revoker>>,
}

/// The standard parts that come from `ConnectDef`.
#[derive(Default)]
struct FromConnect {
    connect: Option<Box<dyn ConnectMethod>>,
    refresher: Option<Box<dyn Refresher>>,
    revoker: Option<Box<dyn Revoker>>,
}

/// What the build reads besides the definition.
pub(crate) struct Inputs<'a> {
    pub(crate) secrets: &'a ProviderSecrets,
    pub(crate) hooks: &'a Hooks,
    pub(crate) clock: &'a Arc<dyn Clock>,
}

/// Checks the parts every definition has (id, hooks, api, identify, icon,
/// scope descriptions). Returns the config keys connecting provides.
fn check_common(def: &ProviderDef, inp: &Inputs<'_>, e: &mut Problems) -> BTreeSet<String> {
    let id_ok = (1..=63).contains(&def.id.0.len())
        && def
            .id
            .0
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    if !id_ok {
        e.add(
            "id",
            "use lowercase letters, digits, dashes and underscores",
        );
    }
    if def.name.trim().is_empty() {
        e.add("name", "needs a name");
    }
    if let Some(icon) = &def.icon_url
        && !Url::parse(icon).is_ok_and(|u| u.scheme() == "https")
    {
        e.add("icon_url", "not an https URL");
    }
    let mut provided = def.connect.as_ref().map(connect_keys).unwrap_or_default();
    for (part, name) in &def.hooks {
        let at = format!("hooks.{part}");
        if !PARTS.contains(&part.as_str()) {
            e.add(
                &at,
                format!("unknown part `{part}`; one of {}", PARTS.join(", ")),
            );
            continue;
        }
        let Some(meta) = inp.hooks.meta(part, name) else {
            e.add(&at, format!("no {part} hook named `{name}`"));
            continue;
        };
        for k in meta.keys {
            check_secret_key(inp.secrets, k, e);
        }
        if meta.clients {
            check_secret_clients("secrets.clients", inp.secrets, e);
        }
        if part == "connect" {
            provided.extend(meta.provides.iter().cloned());
        }
    }
    provided
}

/// Builds the API parts of a resolved definition, or says what is wrong.
pub(crate) fn build_api(
    def: &ProviderDef,
    inp: &Inputs<'_>,
) -> std::result::Result<ApiParts, Vec<Problem>> {
    let mut e = Problems::new(&def.id.0);
    let provided = check_common(def, inp, &mut e);
    let kinds = kinds(def);
    let parts = api_parts(def, &provided, &kinds, inp, &mut e);
    e.done()?;
    let mut e = Problems::new(&def.id.0);
    let (Some(endpoints), Some(signer), Some(identify)) = parts else {
        e.add("api", "could not be built");
        return Err(e.list);
    };
    let mut parts = hooked_api(def, inp, endpoints, signer, identify, &mut e);
    if let Some(parts) = &mut parts
        && def.hooks.contains_key("revoker")
    {
        parts.revoker = apply(&inp.hooks.revoker, "revoker", def, inp, None, &mut e);
    }
    e.done()?;
    parts.ok_or_else(Vec::new)
}

type Api = (
    Option<Box<dyn Endpoints>>,
    Option<Box<dyn Signer>>,
    Option<Box<dyn Identify>>,
);

fn api_parts(
    def: &ProviderDef,
    provided: &BTreeSet<String>,
    kinds: &BTreeMap<String, ValueKind>,
    inp: &Inputs<'_>,
    e: &mut Problems,
) -> Api {
    let Some(api) = &def.api else {
        e.add("api", "missing, and no alias to inherit it from");
        return (None, None, None);
    };
    let endpoints = endpoints(api, provided, e);
    let signer = signer(api, provided, inp.clock, e);
    let mut identify = identify(def, provided, kinds, e);
    if let Some(endpoint) = &api.mcp_endpoint {
        // An MCP server has no "who am I": the account is the server, proven
        // with the MCP handshake (and its identify tool), as MCP connections are.
        let server = UrlTemplate::parse_base(&api.base_url)
            .ok()
            .filter(|t| t.vars().next().is_none())
            .and_then(|t| t.fill(&BTreeMap::new()).ok())
            .and_then(|base| {
                Url::parse(&format!(
                    "{}{endpoint}",
                    base.as_str().trim_end_matches('/')
                ))
                .ok()
            });
        identify = Some(Box::new(McpIdentify::new(
            server,
            crate::mcp::identify_tool(def),
        )));
    }
    (endpoints, signer, identify)
}

fn hooked_api(
    def: &ProviderDef,
    inp: &Inputs<'_>,
    endpoints: Box<dyn Endpoints>,
    signer: Box<dyn Signer>,
    identify: Box<dyn Identify>,
    e: &mut Problems,
) -> Option<ApiParts> {
    let endpoints = apply(
        &inp.hooks.endpoints,
        "endpoints",
        def,
        inp,
        Some(endpoints),
        e,
    );
    let signer = apply(&inp.hooks.signer, "signer", def, inp, Some(signer), e);
    let identify = apply(&inp.hooks.identify, "identify", def, inp, Some(identify), e);
    let standard: Box<dyn Classify> = Box::new(StandardClassify);
    let classify = apply(&inp.hooks.classify, "classify", def, inp, Some(standard), e);
    Some(ApiParts {
        info: info(def),
        identify: identify?,
        endpoints: endpoints?,
        signer: signer?,
        classify: classify?,
        revoker: None,
    })
}

/// Builds one resolved definition's spec, or says everything that is wrong
/// with it. `mcp_oauth` definitions are built by MCP around [`build_api`].
pub(crate) fn build(
    def: &ProviderDef,
    inp: &Inputs<'_>,
) -> std::result::Result<ProviderSpec, Vec<Problem>> {
    let mut e = Problems::new(&def.id.0);
    let provided = check_common(def, inp, &mut e);
    let kinds = kinds(def);
    let Some(connect) = &def.connect else {
        e.add("connect", "missing, and no alias to inherit it from");
        return Err(e.list);
    };
    let style = def
        .hooks
        .get("token_request")
        .and_then(|n| inp.hooks.token_request.get(n))
        .copied()
        .unwrap_or(TokenStyle::Form);
    let join = def
        .hooks
        .get("connect")
        .and_then(|n| inp.hooks.scope_join.get(n))
        .copied()
        .unwrap_or(ScopeJoin::Space);
    let from_connect = connect_parts(&def.id, connect, inp, &kinds, style, join, &mut e);
    let (endpoints, signer, identify) = api_parts(def, &provided, &kinds, inp, &mut e);
    let hooked = |p: &str| def.hooks.contains_key(p);
    if let Some(api) = &def.api
        && !hooked("connect")
        && !hooked("signer")
        && !accepts(&api.auth).contains(&shape(connect))
    {
        e.add(
            "api.auth",
            format!(
                "{:?} cannot sign the {:?} credential this connect makes",
                api.auth,
                shape(connect)
            ),
        );
    }
    e.done()?;

    // Hooks replace exactly one part each; required parts must exist.
    let mut e = Problems::new(&def.id.0);
    let replaces_connect = def
        .hooks
        .get("connect")
        .is_some_and(|n| inp.hooks.connect.contains_key(n));
    let connect = if replaces_connect {
        apply(
            &inp.hooks.connect,
            "connect",
            def,
            inp,
            from_connect.connect,
            &mut e,
        )
    } else {
        from_connect.connect
    };
    let refresher = apply(
        &inp.hooks.refresher,
        "refresher",
        def,
        inp,
        from_connect.refresher,
        &mut e,
    );
    let revoker = apply(
        &inp.hooks.revoker,
        "revoker",
        def,
        inp,
        from_connect.revoker,
        &mut e,
    );
    let api = match (endpoints, signer, identify) {
        (Some(en), Some(s), Some(i)) => hooked_api(def, inp, en, s, i, &mut e),
        _ => None,
    };
    match (connect, api) {
        (Some(connect), Some(api)) => {
            e.done()?;
            Ok(ProviderSpec {
                info: api.info,
                connect,
                identify: api.identify,
                endpoints: api.endpoints,
                signer: api.signer,
                classify: api.classify,
                refresher,
                revoker,
            })
        }
        _ => {
            if e.list.is_empty() {
                e.add(
                    "connect",
                    "this kind is not built from a definition here (mcp_oauth is MCP's)",
                );
            }
            Err(e.list)
        }
    }
}

fn apply<T: ?Sized>(
    reg: &BTreeMap<String, super::hooks::Hook<T>>,
    part: &str,
    def: &ProviderDef,
    inp: &Inputs<'_>,
    standard: Option<Box<T>>,
    e: &mut Problems,
) -> Option<Box<T>> {
    let Some(hook) = def.hooks.get(part).and_then(|name| reg.get(name)) else {
        return standard;
    };
    hook.make(HookInput {
        def,
        secrets: inp.secrets,
        standard,
    })
    .map_err(|err| e.add(format!("hooks.{part}"), err))
    .ok()
}

/// Checks an `mcp_oauth` connect's own fields (MCP builds the method).
pub(crate) fn check_mcp_connect(def: &ProviderDef, e: &mut Problems) {
    if let Some(ConnectDef::McpOauth { scopes, params }) = &def.connect {
        check_scopes("connect.scopes", scopes, e);
        check_params("connect.params", params, e);
        if def.api.as_ref().is_none_or(|a| a.mcp_endpoint.is_none()) {
            e.add(
                "api.mcp_endpoint",
                "an mcp_oauth provider needs its MCP endpoint",
            );
        }
    }
}

fn connect_parts(
    provider: &ProviderId,
    connect: &ConnectDef,
    inp: &Inputs<'_>,
    kinds: &BTreeMap<String, ValueKind>,
    style: TokenStyle,
    join: ScopeJoin,
    e: &mut Problems,
) -> FromConnect {
    let clock = inp.clock.clone();
    match connect {
        ConnectDef::Oauth2Code {
            authorize_url,
            token_url,
            scopes,
            pkce,
            params,
            ask_first,
            token_path,
            token_config,
            revoke_url,
        } => {
            let fields = check_fields("connect.ask_first", ask_first, kinds, e);
            let asked: BTreeSet<String> = ask_first.iter().map(|f| f.name.clone()).collect();
            let saved: BTreeSet<String> = ask_first
                .iter()
                .filter(|f| f.config)
                .map(|f| f.name.clone())
                .collect();
            let authorize = e.url("connect.authorize_url", authorize_url);
            if let Some(t) = &authorize {
                e.provided(
                    "connect.authorize_url",
                    t.vars(),
                    &asked,
                    "add it to ask_first",
                );
                let own = url::form_urlencoded::parse(t.query().unwrap_or_default().as_bytes())
                    .map(|(k, _)| k.into_owned())
                    .filter(|k| RESERVED_PARAMS.contains(&k.as_str()));
                for k in own {
                    e.add(
                        "connect.authorize_url",
                        format!("`{k}` is set by the service; a definition may not set it"),
                    );
                }
            }
            // Token and revoke URLs are used again after connecting, so their
            // values must be saved in config.
            let token = e.url("connect.token_url", token_url);
            if let Some(t) = &token {
                e.provided(
                    "connect.token_url",
                    t.vars(),
                    &saved,
                    "an ask_first field with config: true",
                );
            }
            let revoke = revoke_url
                .as_ref()
                .and_then(|u| e.url("connect.revoke_url", u));
            if let Some(t) = &revoke {
                e.provided(
                    "connect.revoke_url",
                    t.vars(),
                    &saved,
                    "an ask_first field with config: true",
                );
            }
            check_scopes("connect.scopes", scopes, e);
            check_params("connect.params", params, e);
            let token_path: Vec<String> = token_path
                .as_deref()
                .map(|p| p.split('.').map(str::to_owned).collect())
                .unwrap_or_default();
            if token_path.iter().any(String::is_empty) {
                e.add("connect.token_path", "empty segment");
            }
            for (k, p) in token_config {
                let at = format!("connect.token_config.{k}");
                if !is_name(k) {
                    e.add(&at, "bad config key");
                }
                if !p.starts_with('/') {
                    e.add(&at, "a JSON pointer starts with /");
                }
                if asked.contains(k) {
                    e.add(&at, "already asked first");
                }
            }
            let token_config = token_config
                .iter()
                .map(|(k, p)| (k.clone(), p.clone(), kind_of(kinds, k)))
                .collect();
            let clients = check_secret_clients("secrets.clients", inp.secrets, e);
            let (Some(authorize), Some(token), Some(clients)) = (authorize, token, clients) else {
                return FromConnect::default();
            };
            let endpoint = TokenEndpoint {
                url: token,
                style,
                token_path,
            };
            FromConnect {
                revoker: revoke.map(|url| {
                    Box::new(Rfc7009 {
                        endpoint: TokenEndpoint {
                            url,
                            style: TokenStyle::Form,
                            token_path: vec![],
                        },
                        clients: clients.clone(),
                    }) as Box<dyn Revoker>
                }),
                refresher: Some(Box::new(RefreshToken {
                    provider: provider.clone(),
                    endpoint: endpoint.clone(),
                    clients: clients.clone(),
                    clock: clock.clone(),
                })),
                connect: Some(Box::new(OauthCode {
                    authorize,
                    token: endpoint,
                    clients,
                    default_scopes: scopes.clone(),
                    scope_join: join,
                    pkce: *pkce,
                    params: params.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
                    ask_first: fields,
                    token_config,
                    clock,
                })),
            }
        }
        ConnectDef::AppInstall {
            install_url,
            token_url,
            user_token_url,
            installations_url,
        } => {
            let install = e.url("connect.install_url", install_url);
            if let Some(t) = &install {
                e.provided(
                    "connect.install_url",
                    t.vars(),
                    &BTreeSet::new(),
                    "the install URL takes none",
                );
            }
            let install = install.and_then(|t| t.fill(&BTreeMap::new()).ok());
            let token = e.url("connect.token_url", token_url);
            if let Some(t) = &token {
                let have = BTreeSet::from([INSTALLATION_ID.to_owned()]);
                e.provided(
                    "connect.token_url",
                    t.vars(),
                    &have,
                    "only {installation_id}",
                );
            }
            let mut literal = |at: &str, s: &str| {
                let t = e.url(at, s)?;
                e.provided(at, t.vars(), &BTreeSet::new(), "this URL takes none");
                t.fill(&BTreeMap::new()).ok()
            };
            let user_token = literal(
                "connect.user_token_url",
                user_token_url.as_deref().unwrap_or(GITHUB_USER_TOKEN_URL),
            );
            let installations = literal(
                "connect.installations_url",
                installations_url
                    .as_deref()
                    .unwrap_or(GITHUB_INSTALLATIONS_URL),
            );
            let app_id = check_secret_key(inp.secrets, APP_ID_KEY, e);
            let key = check_secret_key(inp.secrets, APP_PRIVATE_KEY, e).and_then(|k| {
                AppKey::parse(&k)
                    .map_err(|p| e.add(format!("secrets.{APP_PRIVATE_KEY}"), p))
                    .ok()
            });
            let clients = check_secret_clients("secrets.clients", inp.secrets, e);
            let (
                Some(install),
                Some(token_url),
                Some(user_token),
                Some(installations),
                Some(app_id),
                Some(key),
                Some(clients),
            ) = (
                install,
                token,
                user_token,
                installations,
                app_id,
                key,
                clients,
            )
            else {
                return FromConnect::default();
            };
            let Ok(user_token) = UrlTemplate::parse(user_token.as_str()) else {
                e.add("connect.user_token_url", "not a URL");
                return FromConnect::default();
            };
            let minter = Arc::new(Minter {
                provider: provider.clone(),
                app_id,
                key,
                token_url,
                clock,
            });
            FromConnect {
                connect: Some(Box::new(AppInstall {
                    install,
                    owner: OwnerCheck {
                        user_token: TokenEndpoint {
                            url: user_token,
                            style,
                            token_path: vec![],
                        },
                        client: clients.current,
                        installations,
                    },
                    minter: minter.clone(),
                })),
                refresher: Some(Box::new(AppRefresher(minter))),
                revoker: None,
            }
        }
        ConnectDef::Form { fields, credential } => {
            let checked = check_fields("connect.fields", fields, kinds, e);
            let field = |n: &str| fields.iter().find(|f| f.name == n);
            let need = |names: &[(&str, bool)], e: &mut Problems| {
                for (n, secret) in names {
                    match field(n) {
                        None => e.add(
                            "connect.fields",
                            format!("this credential needs a field named `{n}`"),
                        ),
                        Some(f) if *secret && !f.secret => {
                            e.add("connect.fields", format!("`{n}` must be secret: true"))
                        }
                        Some(f) if f.config => {
                            e.add("connect.fields", format!("`{n}` cannot be config: true"))
                        }
                        Some(_) => {}
                    }
                }
            };
            let shape = match credential {
                FormCredential::Key => {
                    let keys: Vec<&FieldDef> = fields.iter().filter(|f| !f.config).collect();
                    match keys[..] {
                        [k] if k.secret => Some(FormShape::Key(k.name.clone())),
                        [k] => {
                            e.add(
                                "connect.fields",
                                format!("`{}` must be secret: true", k.name),
                            );
                            None
                        }
                        _ => {
                            e.add(
                                "connect.fields",
                                "a key form needs exactly one field that is not config",
                            );
                            None
                        }
                    }
                }
                FormCredential::Basic => {
                    need(&[("username", false), ("password", true)], e);
                    Some(FormShape::Basic)
                }
                FormCredential::SigningSecret => {
                    need(&[("key_id", false), ("secret", true)], e);
                    Some(FormShape::SigningSecret)
                }
                FormCredential::ClientCredentials { token_url } => {
                    need(&[("client_id", false), ("client_secret", true)], e);
                    let have = connect_keys(connect);
                    let url = e.url("connect.credential.token_url", token_url);
                    if let Some(t) = &url {
                        e.provided(
                            "connect.credential.token_url",
                            t.vars(),
                            &have,
                            "a form field with config: true",
                        );
                    }
                    url.map(|url| {
                        FormShape::ClientCredentials(ClientCredentialsGrant {
                            endpoint: TokenEndpoint {
                                url,
                                style: TokenStyle::Form,
                                token_path: vec![],
                            },
                            clock: clock.clone(),
                        })
                    })
                }
            };
            let Some(shape) = shape else {
                return FromConnect::default();
            };
            let refresher = match &shape {
                FormShape::ClientCredentials(cc) => Some(Box::new(ClientCredentialsGrant {
                    endpoint: cc.endpoint.clone(),
                    clock,
                }) as Box<dyn Refresher>),
                _ => None,
            };
            FromConnect {
                connect: Some(Box::new(FormMethod {
                    fields: checked,
                    shape,
                })),
                refresher,
                revoker: None,
            }
        }
        ConnectDef::McpOauth { .. } => FromConnect::default(),
    }
}

fn endpoints(
    api: &ApiDef,
    provided: &BTreeSet<String>,
    e: &mut Problems,
) -> Option<Box<dyn Endpoints>> {
    let base = UrlTemplate::parse_base(&api.base_url)
        .map_err(|p| e.add("api.base_url", p))
        .ok();
    if let Some(b) = &base {
        e.provided(
            "api.base_url",
            b.vars(),
            provided,
            "a config value saved while connecting",
        );
    }
    for (i, h) in api.allowed_hosts.iter().enumerate() {
        if !is_host_name(h) {
            e.add(
                format!("api.allowed_hosts[{i}]"),
                format!("`{h}` is not a lowercase host name (no scheme, port, path or IP)"),
            );
        }
    }
    let mcp_endpoint = match &api.mcp_endpoint {
        None => None,
        Some(p) => {
            let ok = p.starts_with('/')
                && !p.contains(['?', '#', '{', '}'])
                && (p == "/" || super::template::PathTemplate::parse(p).is_ok());
            if !ok {
                e.add(
                    "api.mcp_endpoint",
                    "a fixed path under the base URL, e.g. /mcp",
                );
            }
            Some(p.clone())
        }
    };
    Some(Box::new(HostLock {
        base: base?,
        allowed: api.allowed_hosts.clone(),
        mcp_endpoint,
    }))
}

fn signer(
    api: &ApiDef,
    provided: &BTreeSet<String>,
    clock: &Arc<dyn Clock>,
    e: &mut Problems,
) -> Option<Box<dyn Signer>> {
    let mut headers = HeaderMap::new();
    for (k, v) in &api.headers {
        let at = format!("api.headers.{k}");
        match (HeaderName::try_from(k.as_str()), HeaderValue::from_str(v)) {
            (Ok(n), _) if FORBIDDEN_HEADERS.contains(&n.as_str()) => {
                e.add(at, "a fixed header may not set this")
            }
            (Ok(n), Ok(v)) => {
                headers.insert(n, v);
            }
            _ => e.add(at, "not a valid header"),
        }
    }
    let inner: Box<dyn Signer> = match &api.auth {
        AuthDef::Bearer => Box::new(BearerSigner),
        AuthDef::Basic => Box::new(BasicSigner),
        AuthDef::Header { name, template } => {
            let other = template.replace(TOKEN_PLACEHOLDER, "");
            if !template.contains(TOKEN_PLACEHOLDER) || other.contains('{') || other.contains('}') {
                e.add(
                    "api.auth.template",
                    "must contain {token} and no other placeholder",
                );
            }
            match HeaderName::try_from(name.as_str()) {
                Ok(n) if !FORBIDDEN_HEADERS[2..].contains(&n.as_str()) => Box::new(HeaderSigner {
                    name: n,
                    template: template.clone(),
                }),
                _ => {
                    e.add("api.auth.name", "not a header the credential may go in");
                    return None;
                }
            }
        }
        AuthDef::Query { name } => {
            if name.is_empty() {
                e.add("api.auth.name", "needs a parameter name");
            }
            Box::new(QuerySigner { name: name.clone() })
        }
        AuthDef::Sigv4 { service } => {
            if service.is_empty()
                || !service
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            {
                e.add("api.auth.service", "not an AWS service name");
            }
            if !provided.contains(REGION) {
                e.add("api.auth", "SigV4 needs a `region` config field");
            }
            Box::new(Sigv4Signer {
                service: service.clone(),
                clock: clock.clone(),
            })
        }
    };
    Some(if headers.is_empty() {
        inner
    } else {
        Box::new(WithHeaders { headers, inner })
    })
}

fn identify(
    def: &ProviderDef,
    provided: &BTreeSet<String>,
    kinds: &BTreeMap<String, ValueKind>,
    e: &mut Problems,
) -> Option<Box<dyn Identify>> {
    let Some(d) = &def.identify else {
        e.add("identify", "missing, and no alias to inherit it from");
        return None;
    };
    let (method, path) = d.request.split_once(' ').unwrap_or(("", ""));
    let method = match method {
        "GET" => Some(http::Method::GET),
        "POST" => Some(http::Method::POST),
        _ => None,
    };
    let path = http::uri::PathAndQuery::try_from(path)
        .ok()
        .filter(|p| p.as_str().starts_with('/') && !p.as_str().contains('{'));
    if method.is_none() || path.is_none() {
        e.add(
            "identify.request",
            "must be `GET /path` or `POST /path`, with no placeholders",
        );
    }
    let pointer = |p: &str| p.is_empty() || p.starts_with('/');
    for (at, p) in [
        ("identify.account_id", &d.account_id),
        ("identify.label", &d.label),
    ] {
        if !pointer(p) {
            e.add(at, "a JSON pointer starts with /");
        }
    }
    if let Some(tool) = &d.tool {
        let mcp = def.api.as_ref().is_some_and(|a| a.mcp_endpoint.is_some());
        if !mcp {
            e.add(
                "identify.tool",
                "only an MCP server (api.mcp_endpoint) has tools",
            );
        }
        if tool.name.trim().is_empty() {
            e.add("identify.tool.name", "empty");
        }
        if d.account_id.is_empty() {
            e.add(
                "identify.account_id",
                "an identify tool needs a pointer to the account ID",
            );
        }
    }
    for (k, p) in &d.config {
        let at = format!("identify.config.{k}");
        if !is_name(k) {
            e.add(&at, "bad config key");
        }
        if !pointer(p) {
            e.add(&at, "a JSON pointer starts with /");
        }
        if provided.contains(k) {
            e.add(&at, "already set while connecting");
        }
    }
    let config = d
        .config
        .iter()
        .map(|(k, p)| (k.clone(), p.clone(), kind_of(kinds, k)))
        .collect();
    Some(Box::new(PointerIdentify {
        method: method?,
        path: path?,
        body: None,
        account_id: d.account_id.clone(),
        label: d.label.clone(),
        config,
    }))
}
