//! The running mock: one vendor's OAuth server and MCP (or API) endpoint.

mod api_key;
mod aps;
mod drive;
mod http;
mod mcp;
mod oauth;
mod site;
mod state;

use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use axum::{
    Router,
    body::to_bytes,
    extract::{Request, State as Shared},
    response::Response,
};
use tokio::net::TcpListener;
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use self::{
    http::Incoming,
    oauth::{DEFAULT_USER, Decision},
    state::{Client, State},
};
use crate::manifest::{CUSTOMER_CLIENT_ID, CUSTOMER_CLIENT_SECRET};
use crate::{
    Profile,
    manifest::CONTROL_PREFIX,
    observation::{ApiKeyObservation, Observation},
};

/// The largest request body the mock reads: above Drive's 5 MB multipart
/// upload limit.
const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

/// A fault a test switches on, for the next matching requests. As JSON
/// (the control API's): `{"TokenError": "invalid_grant"}`,
/// `{"TokenUnavailable": 503}`, `"ForgetClients"`, `"RevokeAll"`,
/// `"RateLimitNow"`, `{"RawTokenResponse": {...}}`.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Fault {
    /// The token endpoint answers with the profile's recorded error for this
    /// OAuth code (`invalid_grant`, `invalid_client`, `server_error`, ...),
    /// or one in the profile's error style when it records none.
    TokenError(String),
    /// The token endpoint answers 5xx.
    TokenUnavailable(u16),
    /// The vendor forgets every registered DCR client. It does so when the
    /// next token or authorization request arrives.
    ForgetClients,
    /// Every outstanding grant is revoked at the vendor (user removed the
    /// app). It happens when the next request with a token arrives: a token
    /// request or an API call.
    RevokeAll,
    /// The API answers the profile's rate-limit response now.
    RateLimitNow,
    /// The token endpoint returns this raw body with this status and
    /// content type, for fuzzing Connect's parsing.
    RawTokenResponse {
        /// The HTTP status.
        status: u16,
        /// The `Content-Type` value.
        content_type: String,
        /// The body, byte for byte.
        body: Vec<u8>,
    },
}

/// What the mock saw, for assertions. Secrets are never recorded: token
/// and code values show as their first four characters.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Recorded {
    /// Clients registered through DCR.
    pub registrations: u32,
    /// Authorization requests that reached the consent screen and were
    /// answered through [`MockVendor::consent`] or [`MockVendor::deny`].
    pub authorizations: u32,
    /// Authorization codes exchanged for tokens.
    pub code_exchanges: u32,
    /// Refresh requests that were given a new access token.
    pub refreshes: u32,
    /// Revocation requests that named a token.
    pub revocations: u32,
    /// MCP or API requests answered for a working token. Rate-limited ones
    /// are in `rate_limited` instead.
    pub api_calls: u32,
    /// MCP or API requests answered with a rate-limit response: the
    /// profile's, or a bare 429 for `RateLimitNow` when it has none.
    pub rate_limited: u32,
    /// Requests to a key-only API's check read, with the issued key, another
    /// value, or none.
    pub api_key_requests: u32,
    /// Each token request's grant type and client auth method, in order,
    /// failed and faulted requests included.
    pub token_requests: Vec<(String, String)>,
    /// Scopes requested at authorization, last first: one space-separated
    /// entry per answered authorization request.
    pub requested_scopes: Vec<String>,
}

/// One running mock vendor on 127.0.0.1. Dropping it stops the server
/// without waiting; [`shutdown`](Self::shutdown) stops it and waits.
pub struct MockVendor {
    state: Arc<Mutex<State>>,
    cancel: CancellationToken,
    tracker: TaskTracker,
}

impl MockVendor {
    /// Starts the mock for `profile` on a free local port.
    ///
    /// Panics when the profile's observation can't be read: load profiles
    /// with [`load_profile`](crate::load_profile), which checks it.
    pub async fn start(profile: Profile) -> Self {
        let observation = Observation::load(&profile.discovery.observed)
            .unwrap_or_else(|reason| panic!("mock vendor {}: {reason}", profile.app));
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("binding a local port for the mock vendor");
        let address = listener
            .local_addr()
            .expect("the mock vendor's listener has an address");
        let key_api = profile.api_key.as_ref().map(|api_key| {
            let observed = ApiKeyObservation::load(&api_key.observed)
                .unwrap_or_else(|reason| panic!("mock vendor {}: {reason}", profile.app));
            api_key::KeyApi::new(&api_key.prefix, observed)
        });
        let site = site::Site::new(
            &profile,
            &observation,
            key_api.as_ref().map(|api| api.observed.path()),
            &format!("http://{address}"),
        );
        let connection = profile.discovery.connection_id.is_some();
        let state = Arc::new(Mutex::new(State::new(profile, site, key_api)));
        if connection {
            state.lock().expect("new mock state").clients.insert(
                CUSTOMER_CLIENT_ID.to_owned(),
                Client {
                    secret: Some(CUSTOMER_CLIENT_SECRET.to_owned()),
                    redirect_uris: None,
                    dynamic: false,
                    cimd: false,
                },
            );
        }

        let router = Router::new().fallback(handle).with_state(state.clone());
        let cancel = CancellationToken::new();
        let tracker = TaskTracker::new();
        let stopped = cancel.clone().cancelled_owned();
        tracker.spawn(async move {
            // Ends when the token is cancelled: on `shutdown` or on drop.
            let _ = axum::serve(listener, router)
                .with_graceful_shutdown(stopped)
                .await;
        });
        tracker.close();
        Self {
            state,
            cancel,
            tracker,
        }
    }

    /// Stops the server and waits until it has closed its listener and
    /// finished the requests in flight.
    pub async fn shutdown(self) {
        self.cancel.cancel();
        self.tracker.wait().await;
    }

    /// Configures the vendor-side OAuth app of an `own_app` vendor: the
    /// client id and secret Connect is given for it. `None` is a public
    /// client. Any https or loopback redirect URI is accepted for it.
    pub fn with_client(self, client_id: &str, client_secret: Option<&str>) -> Self {
        self.state().clients.insert(
            client_id.to_owned(),
            Client {
                secret: client_secret.map(str::to_owned),
                redirect_uris: None,
                dynamic: false,
                cimd: false,
            },
        );
        self
    }

    /// Lifts the profile's rate limit, for a test that is not about it. The
    /// mock's clock only moves with [`advance`](Self::advance), so a
    /// vendor's five requests a second are otherwise five requests in all.
    /// `Fault::RateLimitNow` still answers the profile's limit response.
    pub fn without_rate_limit(self) -> Self {
        self.state().rate_limited = false;
        self
    }

    /// Origin, e.g. `http://127.0.0.1:41234`.
    pub fn uri(&self) -> String {
        self.state().site.origin.clone()
    }

    /// The HTTP control API on this mock's origin.
    pub fn control_url(&self) -> String {
        format!("{}{CONTROL_PREFIX}", self.uri())
    }

    /// The MCP endpoint to put in the registry's `mcp_url` (same path as the
    /// vendor's), or the API base for an API connector.
    pub fn mcp_url(&self) -> String {
        self.state().site.mcp_url.clone()
    }

    /// The account connection's MCP URL, when this vendor has one.
    pub fn connection_url(&self) -> Option<String> {
        self.state().site.connection_url.clone()
    }

    /// The registry URL with the account placeholder left for Connect.
    pub fn mcp_url_template(&self) -> String {
        self.mcp_url().replace(site::MOCK_TENANT, "{tenant}")
    }

    /// Authorization and token endpoints, for an API connector's registry
    /// entry (`[api] authorization_url`, `token_url`).
    pub fn authorization_url(&self) -> String {
        self.state().site.authorization_url.clone()
    }
    /// The token endpoint, for the same entry.
    pub fn token_url(&self) -> String {
        self.state().site.token_url.clone()
    }
    /// The vendor's revocation endpoint, or `/revoke` when its metadata
    /// names none.
    pub fn revocation_url(&self) -> String {
        self.state().site.revocation_url.clone()
    }

    /// The one key a key-only API takes (the profile's `api_key`): what the
    /// user pastes on Connect's key page. `None` for any other vendor.
    pub fn api_key(&self) -> Option<String> {
        self.state().key_api.as_ref().map(|api| api.key.clone())
    }

    /// The URL Connect checks a key at (the registry's `api_key.check_url`),
    /// on the mock.
    pub fn api_key_check_url(&self) -> Option<String> {
        let state = self.state();
        let api = state.key_api.as_ref()?;
        let url = url::Url::parse(&api.observed.check_url).ok()?;
        let query = url
            .query()
            .map(|query| format!("?{query}"))
            .unwrap_or_default();
        Some(format!("{}{}{query}", state.site.origin, url.path()))
    }

    /// Consents as a user would: follows Connect's authorization URL and
    /// returns the redirect back to Connect's callback (with `code` and
    /// `state`, or `error`). `grant` narrows the scopes when the profile lets
    /// the user narrow them; `None` grants what was asked, and an empty
    /// `grant` denies.
    ///
    /// Panics when the vendor would show an error page instead of
    /// redirecting (unknown client, bad redirect URI); see
    /// [`try_consent`](Self::try_consent).
    pub async fn consent(&self, authorization_url: &str, grant: Option<&[&str]>) -> String {
        self.try_consent(authorization_url, grant)
            .await
            .unwrap_or_else(|reason| panic!("the mock vendor showed an error page: {reason}"))
    }

    /// [`consent`](Self::consent), with `Err` saying why the vendor showed
    /// an error page instead of redirecting.
    pub async fn try_consent(
        &self,
        authorization_url: &str,
        grant: Option<&[&str]>,
    ) -> Result<String, String> {
        self.try_consent_as(DEFAULT_USER, authorization_url, grant)
            .await
    }

    /// [`try_consent`](Self::try_consent) as the vendor user `user`. Every
    /// other consent is one default user's; two users matter only where the
    /// vendor tells them apart (`token.workers_oauth_provider`).
    pub async fn try_consent_as(
        &self,
        user: &str,
        authorization_url: &str,
        grant: Option<&[&str]>,
    ) -> Result<String, String> {
        self.state()
            .answer(authorization_url, Decision::Grant(grant), user)
    }

    /// The user declines at the consent screen: the redirect back to
    /// Connect's callback carries `error=access_denied`.
    pub async fn deny(&self, authorization_url: &str) -> String {
        self.state()
            .answer(authorization_url, Decision::Deny, DEFAULT_USER)
            .unwrap_or_else(|reason| panic!("the mock vendor showed an error page: {reason}"))
    }

    /// Moves the mock's clock forward: tokens and rate-limit windows age.
    /// Nothing else moves it, so a test decides what has expired.
    pub fn advance(&self, by: Duration) {
        self.state().now += by;
    }

    /// Switches a fault on for the next `times` matching requests.
    pub fn fault(&self, fault: Fault, times: u32) {
        if times > 0 {
            self.state().faults.push((fault, times));
        }
    }

    /// What the mock has seen so far.
    pub fn recorded(&self) -> Recorded {
        self.state().recorded.clone()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }
}

impl Drop for MockVendor {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// A handler that panicked mid-request poisons the lock; the test that
/// caused it has failed already, so the state is still worth reading.
fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

async fn handle(Shared(state): Shared<Arc<Mutex<State>>>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let Ok(body) = to_bytes(body, MAX_BODY_BYTES).await else {
        return http::empty(413);
    };
    let request = Incoming {
        query: http::parse_form(parts.uri.query().unwrap_or_default().as_bytes()),
        path: parts.uri.path().to_owned(),
        method: parts.method,
        headers: parts.headers,
        body,
    };
    lock(&state).respond(&request)
}
