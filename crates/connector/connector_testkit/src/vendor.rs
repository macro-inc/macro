//! `FakeVendor`: a strict simulated vendor behind `Transport`.
//!
//! One `FakeVendor` plays every vendor a test installs, routing requests by
//! host. It refuses what a real vendor refuses, and can be told to misbehave:
//!
//! - authorize: the exact registered `redirect_uri` and `client_id`; `state`
//!   echoed; PKCE S256 where the profile requires it; `resource` (RFC 8707)
//!   and `iss` on the callback (RFC 9207) for MCP authorization servers;
//! - token: a code works once, with its verifier and redirect URI, and only
//!   with the client authenticating in the profile's style (Basic or body);
//! - refresh: a rotating refresh token works exactly once, then `invalid_grant`;
//! - API: only under its base URL and allowed hosts, only with a live token,
//!   required headers present;
//! - revocation kills every token of that grant.
//!
//! Every token, code, key and client secret it mints comes from [`Canaries`];
//! the app private key goes through [`Canaries::register`].
//!
//! # What the service must match
//!
//! Requests:
//! - Only `https` on the default port reaches a vendor. Any other request
//!   (an unknown host, an IP literal, a private or internal name, `http`) is
//!   refused with `Unavailable` and recorded in [`FakeVendor::strays`].
//!   Redirects come back as they are; nothing is followed.
//! - Token, client-credentials and revocation requests are POSTs with
//!   `Content-Type: application/x-www-form-urlencoded`; no parameter twice.
//!
//! Clients ([`FakeVendor::install`]):
//! - Pre-registered client IDs are `<profile name>-client` (current) and
//!   `<profile name>-retired-<n>`, each with the install's `redirect_uri` as
//!   its only redirect URI and a canary secret (none for `ClientAuth::None`).
//! - An alias that inherits its `connect` shares its parent's OAuth app: its
//!   parent's vendor plays it ([`Profile::serving_alias`]), with the parent's
//!   clients, redirect URI, consent page and token endpoint, and the provider
//!   secrets are stored only under the parent's ID. The connection is the
//!   alias's (its own provider ID); its calls go under the alias's base URL.
//! - `ClientAuth::Basic`: `Authorization: Basic base64(id:secret)` (each part
//!   form-encoded, RFC 6749 §2.3.1) and no `client_secret` in the body.
//!   `ClientAuth::Post`: `client_id` and `client_secret` in the body and no
//!   Basic header. `ClientAuth::None`: `client_id` in the body only. Any other
//!   mix, or both, is 401 `invalid_client`.
//! - A refresh must use the client the grant was issued to.
//!
//! Authorize (`browse`): `response_type=code`, `client_id`, the exact
//! `redirect_uri`, a non-empty `state`, and every parameter the definition
//! fixes (the authorize URL's own query, then `params`, e.g. `owner=user`,
//! `access_type=offline`, `prompt=consent`). PKCE is `code_challenge` (43–128
//! characters) with `code_challenge_method=S256`; `plain` is refused, and so
//! is a public client without PKCE. Scopes are `scope`, space-separated. The
//! callback carries `code` and `state` (then `iss` for MCP), or
//! `error=access_denied` and `state`.
//!
//! Token: `grant_type=authorization_code` needs `code`, the same
//! `redirect_uri`, and `code_verifier` when PKCE was used; codes last ten
//! minutes, and a replayed code also ends the grant it made.
//! `grant_type=refresh_token` needs `refresh_token`. The answer is
//! `{access_token, token_type: "bearer", expires_in?, refresh_token?, scope}`,
//! nested under `token_path`'s parents when the definition has one (Slack:
//! `{ok: true, authed_user: {access_token, ...}, team: {id}}`), with each
//! `token_config` value at its pointer. A Slack-style vendor answers token
//! errors as HTTP 200 `{"ok": false, "error": ...}`.
//!
//! Revocation: the token as the form's `token` (RFC 7009) or a Bearer
//! header; client authentication optional, checked if present. Revoking an
//! access or refresh token ends its whole grant.
//!
//! API: a path-only request goes under `api.base_url` (its path the base
//! path, a `{name}` filling a whole host label or path segment with the
//! account's config value); an absolute URL, a base-URL override, only to a
//! host in `api.allowed_hosts`, at any path. Anything else isn't the API
//! (404 under the base host, a stray elsewhere). The credential as
//! `api.auth` says (a key with `basic` is `base64(key:)`); each
//! `api.headers` entry with exactly its value (else 400); a token is good
//! only on its own account's hosts and paths (a shop's token on its shop). A dead credential is 401 with `WWW-Authenticate: Bearer
//! error="invalid_token"` (Slack style: 200 `ok:false` with `not_authed`,
//! `invalid_auth`, `token_expired` or `token_revoked`). The identify request
//! answers JSON with the account's ID and label at the identify pointers and
//! each `identify.config` value at its pointer; any other path echoes
//! `{ok, account, method, path, query}` (the query without a query-auth
//! credential), or `N` bytes for `?size=N`.
//!
//! Forms ([`FakeVendor::typed`]): an account types the definition's field
//! names. Secret fields, the key field, `password` and `client_secret` are
//! canaries; `username` is the account ID; `client_id` and other plain fields
//! are `<account>-<field>`; config fields get the account's config value.
//! [`Controls::revoke`] replaces an account's secrets, so the old ones fail.
//!
//! Config values: each account has a value for every placeholder and config
//! key: the test's ([`Profile::account_config`]), else `<account>-<key>`
//! (underscores as dashes; adjusted to fit a field's `pattern`), and
//! `installation_id` is a number (4200 plus the account's index).
//!
//! App install: the install page needs `state` and sends the browser to the
//! install's `redirect_uri` with `code`, `installation_id`,
//! `setup_action=install` and `state`. The `code` buys a user token at
//! `user_token_url` (default `https://github.com/login/oauth/access_token`,
//! the app's client in the profile's style), good only for
//! `installations_url` (default `https://api.github.com/user/installations`),
//! which lists `{installations: [{id}]}` the user installed. Installation
//! tokens: `POST` the token URL with `Authorization: Bearer <JWT>`, RS256 over
//! the app's key, `iss` the app ID (string or number), `iat` no later than a
//! minute from now, `exp` in the future, at most ten minutes after `iat` and
//! from now; the answer is 201 `{token, expires_at}` (RFC 3339), an hour. An
//! uninstalled or unknown installation is 404. Provider secrets:
//! [`APP_ID_KEY`] and [`APP_PRIVATE_KEY`] (PKCS#1 PEM), plus the app's OAuth
//! client.
//!
//! MCP ([`Profile::mcp`]; a catalog MCP provider, connect `mcp_oauth`, is
//! the server at `api.base_url` + `api.mcp_endpoint`, whose authorization
//! server takes CIMD clients unless the test says otherwise, see
//! [`Profile::mcp_registration`]; its authorize requests must carry the
//! definition's `params` exactly and ask for every one of its `scopes`,
//! which `scopes_supported` lists too): the server answers JSON-RPC only at that
//! endpoint, so a proxied request to `/` must be sent there. It answers an
//! unauthenticated POST with
//! 401 `WWW-Authenticate: Bearer resource_metadata="<url>", scope="mcp:read"`;
//! the metadata is at `/.well-known/oauth-protected-resource<server path>`
//! only, naming the server URL as `resource` (a server named by URL without
//! the trailing slash of a root URL; a catalog server exactly as `url`
//! serializes it, as Macro Connect sent it) and `https://auth.<server host>`
//! as its authorization server, whose metadata is at
//! `/.well-known/oauth-authorization-server`. A catalog server whose host
//! has a placeholder (`{subdomain}.zendesk.com`) is one server per account
//! (the connect page asks the placeholder first, typed as the account's
//! config value) with one authorization server, `https://auth.<the host's
//! fixed labels>`; authorize must name the consenting account's server. `resource` is
//! required, exactly, on authorize (else the callback carries
//! `error=invalid_target`), token and refresh requests (else 400
//! `invalid_target`). DCR: `POST /register`, JSON, `redirect_uris` all https,
//! `token_endpoint_auth_method` one of `none`, `client_secret_basic`
//! (default), `client_secret_post`; a CIMD-only server has no `/register`
//! (404). CIMD: an https `client_id` is fetched through
//! [`FakeVendor::set_client_metadata`]; its document must name itself as
//! `client_id`, list the `redirect_uri` in `redirect_uris`, and say
//! `token_endpoint_auth_method: "none"`. Calls are POSTed JSON-RPC 2.0 with
//! a live token for this resource; with [`Profile::mcp_sessions`] (also for
//! an own-client app's `mcp_endpoint`), inside a session `initialize` opened.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use bytes::Bytes;
use connector_core::model::{Body, ClientAuth, Error, ProviderSecrets, Result};
use connector_core::ports::outbound::{Clock, Transport};
use url::Url;

use crate::canary::Canaries;

mod api;
mod app;
mod mcp;
mod oauth;
mod profile;
mod state;
mod template;
mod wire;

use state::{Handled, State};

/// The header a stateful MCP server names its session in
/// ([`Profile::mcp_sessions`]).
pub const MCP_SESSION_HEADER: &str = "mcp-session-id";

/// `ProviderSecrets::keys` entry holding a GitHub App's ID.
pub const APP_ID_KEY: &str = "app_id";
/// `ProviderSecrets::keys` entry holding a GitHub App's private key (PEM).
pub const APP_PRIVATE_KEY: &str = "private_key";

/// Fetches a Client ID Metadata Document by its URL, as an authorization
/// server would; `None` when nothing answers there.
pub type MetadataFetch = Arc<dyn Fn(&Url) -> Option<Bytes> + Send + Sync>;

/// A strict simulated vendor (or several), as the service's `Transport`.
/// Cheap to clone; clones share state.
#[derive(Clone)]
pub struct FakeVendor {
    inner: Arc<Mutex<State>>,
}

impl FakeVendor {
    /// No vendors yet; tokens expire by `clock`; secrets come from `canaries`.
    pub fn new(clock: Arc<dyn Clock>, canaries: Canaries) -> Self {
        FakeVendor {
            inner: Arc::new(Mutex::new(State::new(clock, canaries))),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts playing `profile`: its hosts answer from now on. Registers the
    /// profile's OAuth clients (current and retired) with `redirect_uri` as
    /// their only redirect URI, and returns the provider secrets the service
    /// needs for it: the clients with canary secrets and the profile's client
    /// auth style, plus app keys ([`APP_ID_KEY`], [`APP_PRIVATE_KEY`]).
    /// An MCP profile returns empty secrets: its clients come from CIMD or DCR.
    ///
    /// Panics if a vendor with the same name is installed, or if one of the
    /// profile's hosts is another vendor's or a private address.
    pub fn install(&self, profile: Profile, redirect_uri: &Url) -> ProviderSecrets {
        self.lock().install(profile, redirect_uri)
    }

    /// The switches of the installed vendor named `name` (its `Profile::name`).
    /// Panics if none is installed under that name.
    pub fn controls(&self, name: &str) -> Controls {
        assert!(
            self.lock().vendor_named(name).is_some(),
            "no vendor named {name} is installed"
        );
        Controls {
            vendor: self.clone(),
            name: name.to_owned(),
        }
    }

    /// The vendor's page, as a browser sees it: `url` is an authorize or
    /// install URL the service redirected to. The vendor checks it, applies
    /// `consent`, and returns where it sends the browser next (the service's
    /// callback with `code` and `state`, or `error=access_denied`), or refuses
    /// to redirect at all, as real vendors do for a bad `redirect_uri` or
    /// `client_id`. A vendor that is down refuses with `BadRequest`.
    pub fn browse(&self, url: &Url, consent: &Consent) -> std::result::Result<Url, Refusal> {
        let need = self.lock().cimd_needed(url);
        if let Some(need) = need {
            // Fetched without the lock, so the fetcher may call back in.
            let doc = need.fetch.as_ref().and_then(|f| f(&need.url));
            self.lock().learn_cimd(&need, url, doc)?;
        }
        self.lock().browse(url, consent)
    }

    /// What `account` at vendor `name` would type into the form field named
    /// `field` (an API key, a username or password, a shop, a client ID or
    /// secret), if the vendor knows it.
    pub fn typed(&self, name: &str, account: &str, field: &str) -> Option<String> {
        self.lock().typed(name, account, field)
    }

    /// How authorization servers fetch a Client ID Metadata Document named by
    /// a `client_id` URL. Tests point it at the service's own document. With
    /// none set, CIMD clients are refused as unknown.
    pub fn set_client_metadata(&self, fetch: MetadataFetch) {
        self.lock().metadata = Some(fetch);
    }

    /// Every request that reached any vendor through `Transport`, in order.
    /// Strays and requests to a vendor that is down are included: this is
    /// everything the service sent.
    pub fn requests(&self) -> Vec<Seen> {
        self.lock().requests.clone()
    }

    /// Requests no installed vendor would take (an unknown host, a private
    /// address). A strict test expects none.
    pub fn strays(&self) -> Vec<Seen> {
        self.lock().strays.clone()
    }

    /// What has happened at vendor `name` so far. Panics if none is
    /// installed under that name.
    pub fn stats(&self, name: &str) -> Stats {
        let state = self.lock();
        let v = state
            .vendor_named(name)
            .unwrap_or_else(|| panic!("no vendor named {name} is installed"));
        state.stats(v)
    }

    /// Answers one request. Around a request to a token endpoint (code
    /// exchange, refresh, client credentials, an installation token, DCR)
    /// the task yields twice: before the vendor reads the request's
    /// credential and after it has spent it, so concurrent refreshes of one
    /// grant interleave on every run, even on one thread, and a pipeline
    /// that refreshes without its lock is caught. The vendor's own state
    /// changes atomically under its lock, so the answers don't depend on
    /// the interleaving.
    async fn answer(&self, req: http::Request<Bytes>) -> Handled {
        let seen = Self::seen(req);
        let issues_tokens = self.lock().issues_tokens(&seen);
        if issues_tokens {
            // A scheduling point, not a wait: other tasks run here.
            tokio::task::yield_now().await;
        }
        let handled = self.lock().handle(&seen);
        if issues_tokens {
            tokio::task::yield_now().await;
        }
        handled
    }

    fn seen(req: http::Request<Bytes>) -> Seen {
        let (parts, body) = req.into_parts();
        let text = parts.uri.to_string();
        let url = Url::parse(&text)
            .or_else(|_| Url::parse(&format!("relative:{text}")))
            .or_else(|_| Url::parse("relative:unparsable"))
            .expect("a fixed URL parses");
        Seen {
            method: parts.method,
            url,
            headers: parts.headers,
            body,
        }
    }
}

#[async_trait]
impl Transport for FakeVendor {
    async fn send(&self, req: http::Request<Bytes>) -> Result<http::Response<Bytes>> {
        match self.answer(req).await {
            Handled::Refused => Err(Error::Unavailable),
            Handled::Answer(res, _) => Ok(res),
        }
    }

    /// Like `send`, with the body arriving as the vendor's [`StreamMode`] says.
    async fn stream(&self, req: http::Request<Bytes>) -> Result<http::Response<Body>> {
        match self.answer(req).await {
            Handled::Refused => Err(Error::Unavailable),
            Handled::Answer(res, mode) => Ok(res.map(|b| wire::body(b, mode))),
        }
    }
}

/// One request as a vendor saw it.
#[derive(Clone, Debug)]
pub struct Seen {
    /// The request method.
    pub method: http::Method,
    /// The full URL, query included.
    pub url: Url,
    /// Every header as sent.
    pub headers: http::HeaderMap,
    /// The body as sent.
    pub body: Bytes,
}

/// Counters for one vendor.
///
/// A grant's first token (at connect) is not a refresh; every later token
/// on the same grant is: a refresh-token grant, a client-credentials re-run,
/// a newly minted installation token.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Consent or install pages that sent the browser back with a code or install.
    pub authorizations: usize,
    /// Codes exchanged for tokens.
    pub code_exchanges: usize,
    /// Refreshes served (refresh-token grants, client-credentials re-runs, minted installation tokens).
    pub refreshes: usize,
    /// Refreshes refused (a spent rotating token, a revoked grant).
    pub refused_refreshes: usize,
    /// Revocation requests that ended a grant.
    pub revocations: usize,
    /// API calls answered with a live token.
    pub api_calls: usize,
    /// API calls refused (no token, a dead token, a missing header, a wrong host).
    pub refused_calls: usize,
    /// Dynamic client registrations (DCR).
    pub registrations: usize,
    /// Client ID Metadata Documents fetched.
    pub metadata_fetches: usize,
    /// MCP sessions opened ([`Profile::mcp_sessions`]).
    pub mcp_sessions_opened: usize,
    /// MCP sessions ended by `DELETE`.
    pub mcp_sessions_ended: usize,
    /// Grants still live (at least one usable token).
    pub live_grants: usize,
}

/// The user's choice on the vendor's page, and what they type into forms.
#[derive(Clone, Debug)]
pub enum Consent {
    /// Sign in as `account` and approve everything asked. Forms get the
    /// values the vendor knows for `account` (see [`FakeVendor::typed`]).
    Approve {
        /// The vendor account, e.g. `alice`.
        account: String,
    },
    /// Sign in as `account` and approve only `scopes`.
    ApproveScopes {
        /// The vendor account.
        account: String,
        /// The scopes granted, as the vendor spells them.
        scopes: Vec<String>,
    },
    /// Press "Deny": back to the callback with `error=access_denied`.
    Decline,
    /// Approve as `account`, but type exactly `values` into forms (a wrong
    /// key, a shop with a dot in it); fields not listed get the account's.
    Typed {
        /// The vendor account.
        account: String,
        /// Form field name to value.
        values: BTreeMap<String, String>,
    },
}

impl Consent {
    /// Approve as `account`.
    pub fn approve(account: &str) -> Consent {
        Consent::Approve {
            account: account.to_owned(),
        }
    }

    /// The account signing in; `None` for [`Consent::Decline`].
    pub fn account(&self) -> Option<&str> {
        match self {
            Consent::Approve { account }
            | Consent::ApproveScopes { account, .. }
            | Consent::Typed { account, .. } => Some(account),
            Consent::Decline => None,
        }
    }
}

/// Why a vendor's page refused to send the browser back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// No installed vendor serves that host.
    UnknownHost,
    /// The `client_id` isn't registered (or its metadata document didn't load).
    UnknownClient,
    /// The `redirect_uri` isn't exactly a registered one.
    RedirectUriMismatch,
    /// No `state`.
    MissingState,
    /// PKCE S256 is required and missing or not S256.
    PkceRequired,
    /// The account isn't one the vendor knows.
    UnknownAccount,
    /// Anything else wrong with the request.
    BadRequest(String),
}

/// How one vendor behaves. Built from a definition (catalog apps) or for an
/// MCP server, then tuned.
#[derive(Clone, Debug)]
pub struct Profile {
    /// The vendor's name: the definition's provider ID, or the MCP server's host.
    pub name: String,
    kind: profile::Kind,
    /// The APIs it serves: its definition's, then each alias's sharing its app.
    apis: Vec<profile::Api>,
    client_auth: ClientAuth,
    pkce: bool,
    /// `Some(rotating)` when refresh tokens are issued.
    refresh: Option<bool>,
    ttl: Option<u64>,
    retired: usize,
    accounts: Vec<profile::AccountSpec>,
    dead: profile::DeadStyle,
    fixed: Vec<profile::Fixed>,
    /// Whether its MCP endpoint keeps sessions ([`Profile::mcp_sessions`]).
    mcp_sessions: bool,
    /// The tool its MCP endpoint says who the caller is with
    /// ([`Profile::mcp_identify_tool`]).
    identify_tool: Option<mcp::IdentifyToolSpec>,
}

/// How an MCP authorization server lets clients in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpRegistration {
    /// Client ID Metadata Documents only.
    Cimd,
    /// Dynamic client registration only.
    Dcr,
    /// Both; CIMD advertised.
    Both,
}

impl Profile {
    /// The client authentication the token endpoint demands.
    pub fn client_auth(mut self, auth: ClientAuth) -> Self {
        self.client_auth = auth;
        self
    }

    /// Requires PKCE S256 on authorize and token.
    pub fn pkce_required(mut self, on: bool) -> Self {
        self.pkce = on;
        self
    }

    /// Issues refresh tokens, each usable once (`rotating`) or many times.
    pub fn refresh(mut self, issue: bool, rotating: bool) -> Self {
        self.refresh = issue.then_some(rotating);
        self
    }

    /// Access tokens live this long; `None` means they never expire.
    pub fn token_ttl(mut self, secs: Option<u64>) -> Self {
        self.ttl = secs;
        self
    }

    /// Also registers `n` retired clients whose grants still refresh.
    pub fn retired_clients(mut self, n: usize) -> Self {
        self.retired = n;
        self
    }

    /// Makes its MCP endpoint (an MCP server, or an own-client app's
    /// `api.mcp_endpoint`) a stateful Streamable HTTP server, as Pipedrive's
    /// is: a POSTed `initialize` without a session opens one, named in the
    /// answer's [`MCP_SESSION_HEADER`] (an SSE answer when the request
    /// accepts `text/event-stream`); every other request must carry that
    /// header (400 without it, 404 for a session it doesn't know), and the
    /// session takes nothing but `notifications/initialized` until it has
    /// had it (400). `DELETE` with the header ends the session (204). The
    /// token is checked first, as without sessions. No effect on other
    /// vendors.
    pub fn mcp_sessions(mut self, on: bool) -> Self {
        self.mcp_sessions = on;
        self
    }

    /// Makes its MCP endpoint answer `tools/call` of tool `name` (any
    /// arguments) with the caller's account: a JSON object, as the first
    /// text content, holding the account ID at pointer `account_id` and its
    /// label at `label` (GitHub's `get_me`: `/id`, `/login`). A catalog
    /// definition with `identify.tool` gets this from the definition.
    pub fn mcp_identify_tool(mut self, name: &str, account_id: &str, label: &str) -> Self {
        self.identify_tool = Some(mcp::IdentifyToolSpec {
            name: name.to_owned(),
            account_id: account_id.to_owned(),
            label: label.to_owned(),
        });
        self
    }

    /// For an MCP server: its authorization server's token responses carry
    /// an OpenID Connect `id_token` (unsigned) whose `sub` is the account ID
    /// and `email` its label. No effect on other vendors.
    pub fn mcp_id_token(mut self, on: bool) -> Self {
        if let profile::Kind::Mcp(m) = &mut self.kind {
            m.id_token = on;
        }
        self
    }

    /// For an MCP server: its authorization server lists a
    /// `userinfo_endpoint` (`/userinfo`) answering a live token with
    /// `{"sub": <account ID>, "email": <label>}`. No effect on other vendors.
    pub fn mcp_userinfo(mut self, on: bool) -> Self {
        if let profile::Kind::Mcp(m) = &mut self.kind {
            m.userinfo = on;
        }
        self
    }

    /// Adds an account the vendor knows: `id` is what identify reports as
    /// the account ID, `label` as its label. An existing `id` gets the new
    /// label. Account IDs should be lowercase DNS labels: generated config
    /// values start with them.
    pub fn account(mut self, id: &str, label: &str) -> Self {
        self.add_account(id, label);
        self
    }
}

/// Switches on one installed vendor. Cheap to clone.
#[derive(Clone)]
pub struct Controls {
    vendor: FakeVendor,
    name: String,
}

/// How API calls misbehave until [`Controls::behave`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Misbehave {
    /// Slack style: HTTP 200 with `{"ok": false, "error": <code>}` (`invalid_auth`, `missing_scope`, `ratelimited`).
    SlackOkFalse(String),
    /// Google style: 403 with `rateLimitExceeded`, which is a rate limit, not a permission.
    GoogleRateLimit,
    /// 429 with `Retry-After`.
    TooManyRequests {
        /// The `Retry-After` value.
        retry_after_secs: u64,
    },
    /// 403 with `WWW-Authenticate: Bearer error="insufficient_scope", scope="..."`.
    InsufficientScope(Vec<String>),
    /// 401 even with a live token.
    Unauthorized,
    /// 401 with a live token, only for requests with this method (as Coda's
    /// MCP server answers a session's `DELETE`); every other request is
    /// answered as usual.
    UnauthorizedOn(http::Method),
}

/// How a vendor is down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Down {
    /// The connection is refused: `Transport` returns `Unavailable`.
    Refused,
    /// Every request answers 503.
    Unavailable503,
}

/// How streamed API bodies arrive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamMode {
    /// One chunk.
    Whole,
    /// In chunks of this many bytes.
    Chunks(usize),
    /// The head arrives, then the body never does.
    Stall,
    /// The body breaks with an error after this many bytes.
    BreakAfter(usize),
}

impl Controls {
    fn with<R>(&self, f: impl FnOnce(&mut State, usize) -> R) -> R {
        let mut state = self.vendor.lock();
        let v = state
            .vendor_named(&self.name)
            .unwrap_or_else(|| panic!("no vendor named {} is installed", self.name));
        f(&mut state, v)
    }

    /// Every access token issued so far expires now (refresh tokens live on).
    pub fn expire_tokens(&self) {
        self.with(|s, v| s.expire_tokens(v));
    }

    /// Ends every grant of `account`: its access and refresh tokens die. A
    /// form's typed secrets are replaced (the old key or password stops
    /// working) and an app install is removed, so the account must connect
    /// again.
    pub fn revoke(&self, account: &str) {
        self.with(|s, v| s.revoke_account(v, account));
    }

    /// The vendor changes the secret of its current client (and of every
    /// retired one, and of any client registered by DCR), so the secret
    /// Macro holds is refused at the token endpoint with `401
    /// invalid_client`: on code exchange, refresh, an app's user sign-in,
    /// and revocation when it authenticates. Macro's own credential is
    /// wrong, not the user's grant: grants and their tokens live on, and API
    /// calls with a live token still work. A public client has no secret to
    /// change, and a client-credentials form's client is the user's own,
    /// so neither is touched.
    pub fn rotate_client_secret(&self) {
        self.with(|s, v| s.rotate_client_secrets(v));
    }

    /// Turns refresh-token rotation on or off from now on.
    pub fn set_rotation(&self, on: bool) {
        self.with(|s, v| s.vendors[v].rotating = on);
    }

    /// API calls answer like `m` until [`Controls::behave`].
    pub fn misbehave(&self, m: Misbehave) {
        self.with(|s, v| s.vendors[v].misbehave = Some(m));
    }

    /// Every revocation request is refused with 401 `invalid_client`, as
    /// Todoist's and Atlassian's answered a public client's, until called
    /// with `false`; nothing is revoked.
    pub fn refuse_revocations(&self, on: bool) {
        self.with(|s, v| s.vendors[v].refuse_revocations = on);
    }

    /// API calls answer normally again.
    pub fn behave(&self) {
        self.with(|s, v| s.vendors[v].misbehave = None);
    }

    /// The vendor goes down.
    pub fn down(&self, how: Down) {
        self.with(|s, v| s.vendors[v].down = Some(how));
    }

    /// The vendor comes back.
    pub fn up(&self) {
        self.with(|s, v| s.vendors[v].down = None);
    }

    /// How streamed bodies arrive from now on.
    pub fn stream(&self, mode: StreamMode) {
        self.with(|s, v| s.vendors[v].stream = mode);
    }
}

#[cfg(test)]
mod test;
