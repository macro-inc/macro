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
//! - API: only its own hosts, only with a live token, required headers present;
//! - revocation kills every token of that grant.
//!
//! Every token, code, key and client secret it mints comes from [`Canaries`].

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bytes::Bytes;
use connector_core::model::{Body, ClientAuth, ProviderSecrets, Result};
use connector_core::ports::outbound::{Clock, Transport};
use connector_core::provider_def::ProviderDef;
use url::Url;

use crate::canary::Canaries;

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

struct State {
    clock: Arc<dyn Clock>,
    canaries: Canaries,
}

impl FakeVendor {
    /// No vendors yet; tokens expire by `clock`; secrets come from `canaries`.
    pub fn new(clock: Arc<dyn Clock>, canaries: Canaries) -> Self {
        FakeVendor {
            inner: Arc::new(Mutex::new(State { clock, canaries })),
        }
    }

    /// Starts playing `profile`: its hosts answer from now on. Registers the
    /// profile's OAuth clients (current and retired) with `redirect_uri` as
    /// their only redirect URI, and returns the provider secrets the service
    /// needs for it: the clients with canary secrets and the profile's client
    /// auth style, plus app keys ([`APP_ID_KEY`], [`APP_PRIVATE_KEY`]).
    /// An MCP profile returns empty secrets: its clients come from CIMD or DCR.
    pub fn install(&self, profile: Profile, redirect_uri: &Url) -> ProviderSecrets {
        let _ = (profile, redirect_uri, &self.inner);
        todo!("FakeVendor::install")
    }

    /// The switches of the installed vendor named `name` (its `Profile::name`).
    pub fn controls(&self, name: &str) -> Controls {
        let _ = name;
        todo!("FakeVendor::controls")
    }

    /// The vendor's page, as a browser sees it: `url` is an authorize or
    /// install URL the service redirected to. The vendor checks it, applies
    /// `consent`, and returns where it sends the browser next (the service's
    /// callback with `code` and `state`, or `error=access_denied`), or refuses
    /// to redirect at all, as real vendors do for a bad `redirect_uri` or
    /// `client_id`.
    pub fn browse(&self, url: &Url, consent: &Consent) -> std::result::Result<Url, Refusal> {
        let _ = (url, consent);
        todo!("FakeVendor::browse")
    }

    /// What `account` at vendor `name` would type into the form field named
    /// `field` (an API key, a username or password, a shop, a client ID or
    /// secret), if the vendor knows it.
    pub fn typed(&self, name: &str, account: &str, field: &str) -> Option<String> {
        let _ = (name, account, field);
        todo!("FakeVendor::typed")
    }

    /// How authorization servers fetch a Client ID Metadata Document named by
    /// a `client_id` URL. Tests point it at the service's own document. With
    /// none set, CIMD clients are refused as unknown.
    pub fn set_client_metadata(&self, fetch: MetadataFetch) {
        let _ = fetch;
        todo!("FakeVendor::set_client_metadata")
    }

    /// Every request that reached any vendor through `Transport`, in order.
    pub fn requests(&self) -> Vec<Seen> {
        todo!("FakeVendor::requests")
    }

    /// Requests no installed vendor would take (an unknown host, a private
    /// address). A strict test expects none.
    pub fn strays(&self) -> Vec<Seen> {
        todo!("FakeVendor::strays")
    }

    /// What has happened at vendor `name` so far.
    pub fn stats(&self, name: &str) -> Stats {
        let _ = name;
        todo!("FakeVendor::stats")
    }
}

#[async_trait]
impl Transport for FakeVendor {
    async fn send(&self, _req: http::Request<Bytes>) -> Result<http::Response<Bytes>> {
        todo!("FakeVendor::send")
    }

    async fn stream(&self, _req: http::Request<Bytes>) -> Result<http::Response<Body>> {
        todo!("FakeVendor::stream")
    }
}

impl State {
    #[expect(dead_code, reason = "skeleton: filled in by the vendor builder")]
    fn parts(&self) -> (&Arc<dyn Clock>, &Canaries) {
        (&self.clock, &self.canaries)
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
    /// A vendor that behaves as `def` says: its authorize, token and revoke
    /// URLs, hosts (placeholders filled per account), API auth style, token
    /// path, `token_config`, identify request and pointers, required headers,
    /// app install, form credential, or catalog MCP server. Two accounts,
    /// `alice` and `bob`. Errors on a definition it can't play.
    pub fn from_def(def: &ProviderDef) -> std::result::Result<Profile, String> {
        let _ = def;
        todo!("Profile::from_def")
    }

    /// An MCP server at `server_url` (protected-resource metadata, JSON-RPC
    /// at the URL, `WWW-Authenticate` challenges) with its own authorization
    /// server (metadata, PKCE, `resource`, `iss`, rotating refresh), letting
    /// clients in by `registration`.
    pub fn mcp(server_url: &Url, registration: McpRegistration) -> Profile {
        let _ = (server_url, registration);
        todo!("Profile::mcp")
    }

    /// The client authentication the token endpoint demands.
    pub fn client_auth(self, auth: ClientAuth) -> Self {
        let _ = auth;
        todo!("Profile::client_auth")
    }

    /// Requires PKCE S256 on authorize and token.
    pub fn pkce_required(self, on: bool) -> Self {
        let _ = on;
        todo!("Profile::pkce_required")
    }

    /// Issues refresh tokens, each usable once (`rotating`) or many times.
    pub fn refresh(self, issue: bool, rotating: bool) -> Self {
        let _ = (issue, rotating);
        todo!("Profile::refresh")
    }

    /// Access tokens live this long; `None` means they never expire.
    pub fn token_ttl(self, secs: Option<u64>) -> Self {
        let _ = secs;
        todo!("Profile::token_ttl")
    }

    /// Also registers `n` retired clients whose grants still refresh.
    pub fn retired_clients(self, n: usize) -> Self {
        let _ = n;
        todo!("Profile::retired_clients")
    }

    /// Adds an account the vendor knows: `id` is what identify reports as
    /// the account ID, `label` as its label.
    pub fn account(self, id: &str, label: &str) -> Self {
        let _ = (id, label);
        todo!("Profile::account")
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
    /// Every access token issued so far expires now (refresh tokens live on).
    pub fn expire_tokens(&self) {
        let _ = (&self.vendor, &self.name);
        todo!("Controls::expire_tokens")
    }

    /// Ends every grant of `account`: its access and refresh tokens die.
    pub fn revoke(&self, account: &str) {
        let _ = account;
        todo!("Controls::revoke")
    }

    /// Turns refresh-token rotation on or off from now on.
    pub fn set_rotation(&self, on: bool) {
        let _ = on;
        todo!("Controls::set_rotation")
    }

    /// API calls answer like `m` until [`Controls::behave`].
    pub fn misbehave(&self, m: Misbehave) {
        let _ = m;
        todo!("Controls::misbehave")
    }

    /// API calls answer normally again.
    pub fn behave(&self) {
        todo!("Controls::behave")
    }

    /// The vendor goes down.
    pub fn down(&self, how: Down) {
        let _ = how;
        todo!("Controls::down")
    }

    /// The vendor comes back.
    pub fn up(&self) {
        todo!("Controls::up")
    }

    /// How streamed bodies arrive from now on.
    pub fn stream(&self, mode: StreamMode) {
        let _ = mode;
        todo!("Controls::stream")
    }
}
