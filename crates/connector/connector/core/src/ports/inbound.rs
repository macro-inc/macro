//! Inbound ports: what drives the core. The core implements every one; the
//! HTTP edge, the scheduler and tests call them. Each takes the Macro user it
//! acts for, already verified by whoever calls.

use async_trait::async_trait;
use bytes::Bytes;

use crate::model::{
    Body, Caller, ConnectOptions, ConnectSession, ConnectTarget, Connection, ConnectionId, Input,
    MacroUserId, Provider, Result, RevokeOutcome, Screen, SessionId, SessionOutcome,
};

/// Connecting an app. Used by Macro's web app.
#[async_trait]
pub trait Connect: Send + Sync {
    async fn providers(&self) -> Result<Vec<Provider>>;
    /// Start a flow; returns a link to the hosted connect page.
    async fn begin(
        &self,
        user: &MacroUserId,
        target: ConnectTarget,
        opts: ConnectOptions,
    ) -> Result<ConnectSession>;
    /// How a flow ended. The only trustworthy result of a flow.
    async fn session(&self, user: &MacroUserId, id: &SessionId) -> Result<SessionOutcome>;
    /// Finish a flow from the browser that completed it (RFC 9700 §4.7: the
    /// authorization response is bound to the user who started the flow).
    /// The callback stores nothing: it parks the grant on the session and
    /// sends the browser to Macro's callback with `session` and a one-time
    /// `confirm` code. Macro's web app, signed in as `user` in that browser,
    /// passes the code here; only then is the connection stored and
    /// `Connected` recorded. `NotFound` unless the session is `user`'s and
    /// waiting for confirmation; `Invalid` for a wrong or reused code.
    /// Fails closed by default.
    async fn confirm(
        &self,
        _user: &MacroUserId,
        _id: &SessionId,
        _code: &str,
    ) -> Result<Connection> {
        Err(crate::model::Error::Unavailable)
    }
}

/// Seeing and removing connections.
#[async_trait]
pub trait Connections: Send + Sync {
    async fn list(&self, user: &MacroUserId) -> Result<Vec<Connection>>;
    async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> Result<Connection>;
    /// Revokes upstream where possible, then deletes the credential
    /// whatever the provider said. Returns what became of the grant at the
    /// provider (also on the `Disconnected` event).
    async fn disconnect(&self, user: &MacroUserId, id: &ConnectionId) -> Result<RevokeOutcome>;
}

/// Calling a connected app.
///
/// Works like Nango's proxy. `req`'s URI is normally a path and query
/// ("/v1/search?q=x"), sent under the provider's base URL. An absolute `https`
/// URL on the base URL's own host is that path under the base (a base path it
/// already starts with isn't repeated); on a host in the provider's
/// `allowed_hosts` it is a base-URL override; anything else is `Invalid`
/// (`http`, a port, userinfo, any other host). For an MCP provider,
/// path "/" is its MCP endpoint (base URL plus `mcp_endpoint`). Any
/// `Authorization` header is replaced. Returns once the provider's response
/// head is in and checked; the body then streams. Every `Err` is decided
/// before the response is returned.
#[async_trait]
pub trait Proxy: Send + Sync {
    async fn call(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>>;
    /// `call` for a verified caller: the same call as `caller.user`, with
    /// the caller's agent, routine and token ID in the audit. The edge calls
    /// this one. Default: `call` as the user, without those fields.
    async fn call_as(
        &self,
        caller: &Caller,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        self.call(&caller.user, id, req).await
    }
}

/// The hosted connect page. The edge serves `/connect/{session}` and the OAuth
/// callback, and turns each request into one call here. No Macro user token:
/// the session (or the `state` on a callback) identifies the flow.
#[async_trait]
pub trait HostedFlow: Send + Sync {
    /// The page was opened, or a form on it was submitted.
    async fn page(&self, session: &SessionId, input: Input) -> Result<Screen>;
    /// The browser came back to the service's callback URL with these query
    /// parameters; the session is found from `state`.
    async fn callback(&self, query: std::collections::BTreeMap<String, String>) -> Result<Screen>;
}

/// Background work, driven by a scheduler.
#[async_trait]
pub trait Housekeeping: Send + Sync {
    /// Refresh tokens that expire before `horizon_secs` from now; returns how
    /// many were refreshed. Keeps idle grants on short-lived refresh tokens alive.
    async fn refresh_due(&self, horizon_secs: u64, limit: usize) -> Result<usize>;
    /// Mark pending sessions past their expiry as `Expired`.
    async fn expire_sessions(&self) -> Result<usize>;
}
