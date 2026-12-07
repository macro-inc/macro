//! Outbound ports: what the core needs from the world. Each has one production
//! adapter and one testkit adapter, and both pass the same contract suite.
//! Nothing in the core touches the network, storage, keys, time or randomness
//! except through these.

use async_trait::async_trait;
use bytes::Bytes;
use url::Url;

use crate::model::{
    AuditEntry, Body, Caller, ClientId, Connection, ConnectionId, Credential, Event, FlowState,
    MacroUserId, OAuthClient, ProviderId, ProviderSecrets, Result, Sealed, SessionId,
    SessionOutcome, Status, StoredConnection, StoredSession,
};

/// The only way out to the internet. Production: one configured `reqwest`
/// client (fixed egress IPs, no redirects, a DNS resolver that refuses private
/// and internal addresses, connect and idle timeouts).
#[async_trait]
pub trait Transport: Send + Sync {
    /// Buffered: token exchange, discovery, identify, revoke.
    async fn send(&self, req: http::Request<Bytes>) -> Result<http::Response<Bytes>>;
    /// Streamed: proxied calls.
    async fn stream(&self, req: http::Request<Bytes>) -> Result<http::Response<Body>>;
}

#[async_trait]
pub trait ConnectionRepo: Send + Sync {
    /// `NotFound` unless the connection exists and belongs to `user`.
    async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> Result<StoredConnection>;
    async fn list(&self, user: &MacroUserId) -> Result<Vec<Connection>>;
    /// Insert, or update the row with the same (user, provider, account): a
    /// reconnect keeps its `ConnectionId`. Returns the stored connection.
    async fn upsert(&self, row: StoredConnection) -> Result<StoredConnection>;
    /// Replace the sealed credential, with its `expires_at` and
    /// `issued_at`, only if the row is still at `version`.
    /// Returns false (and changes nothing) if someone else wrote first.
    async fn swap_sealed(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        version: u64,
        sealed: Sealed,
        expires_at: Option<u64>,
        issued_at: Option<u64>,
    ) -> Result<bool>;
    async fn set_status(&self, user: &MacroUserId, id: &ConnectionId, status: Status)
    -> Result<()>;
    async fn delete(&self, user: &MacroUserId, id: &ConnectionId) -> Result<()>;
    /// Active connections whose token expires before `before`, oldest first.
    async fn expiring(&self, before: u64, limit: usize)
    -> Result<Vec<(MacroUserId, ConnectionId)>>;
}

#[async_trait]
pub trait SessionRepo: Send + Sync {
    async fn create(&self, session: StoredSession) -> Result<()>;
    /// `NotFound` unless the session exists and is still `Pending`.
    async fn pending(&self, id: &SessionId) -> Result<StoredSession>;
    async fn set_state(&self, id: &SessionId, state: FlowState) -> Result<()>;
    /// Replace a pending session's state with `new` only if it is still
    /// `expected`, atomically: of two swaps from the same state, exactly one
    /// returns `true`; the other changes nothing and returns `false`.
    /// `NotFound` unless the session exists and is still `Pending`. The
    /// default refuses (`Unavailable`): a read-then-write here would race.
    async fn swap_state(
        &self,
        _id: &SessionId,
        _expected: &FlowState,
        _new: FlowState,
    ) -> Result<bool> {
        Err(crate::model::Error::Unavailable)
    }
    /// Record how the flow ended. Only the first call wins; later ones return
    /// `Invalid`, so a session can't be finished twice.
    async fn finish(&self, id: &SessionId, outcome: SessionOutcome) -> Result<()>;
    /// `NotFound` unless the session belongs to `user`.
    async fn outcome(&self, user: &MacroUserId, id: &SessionId) -> Result<SessionOutcome>;
    /// Pending sessions past `now`, for `Housekeeping`.
    async fn overdue(&self, now: u64, limit: usize) -> Result<Vec<SessionId>>;
}

/// Envelope encryption bound to (user, connection): a sealed value copied to
/// another row does not open.
#[async_trait]
pub trait Vault: Send + Sync {
    async fn seal(&self, user: &MacroUserId, id: &ConnectionId, c: &Credential) -> Result<Sealed>;
    async fn open(&self, user: &MacroUserId, id: &ConnectionId, s: &Sealed) -> Result<Credential>;
}

/// Provider-level secrets (Secrets Manager in production).
#[async_trait]
pub trait Secrets: Send + Sync {
    async fn provider(&self, id: &ProviderId) -> Result<ProviderSecrets>;
}

/// Clients the service registered dynamically at MCP authorization servers.
/// Keyed by issuer, holding every client ever registered there, because
/// replaced clients still back live grants.
#[async_trait]
pub trait ClientRegistry: Send + Sync {
    /// The client new grants at `issuer` use.
    async fn current(&self, issuer: &Url) -> Result<Option<OAuthClient>>;
    /// A specific client, current or replaced.
    async fn get(&self, issuer: &Url, id: &ClientId) -> Result<Option<OAuthClient>>;
    /// Make `client` current unless another one became current first; returns
    /// whichever is current afterwards. Two first connects at once register
    /// twice, and both use the winner.
    async fn put_if_absent(&self, issuer: &Url, client: OAuthClient) -> Result<OAuthClient>;
}

/// One refresh per connection at a time, across instances.
#[async_trait]
pub trait RefreshLock: Send + Sync {
    /// Held until the returned guard is dropped.
    async fn acquire(&self, id: &ConnectionId) -> Result<Box<dyn Send>>;
}

/// Verifies the bearer token a Macro service presents (in production the
/// connector token, `connector_token`: audience-bound, minted for one Macro
/// user, possibly for an agent or routine acting for them) and returns the
/// Macro user it names. Not a credential for anyone's app. Used by the edge
/// only.
pub trait MacroTokens: Send + Sync {
    fn verify(&self, bearer: &str) -> Result<MacroUserId>;
    /// `verify`, with what the token says about the caller for the audit
    /// (agent, routine, token ID). The edge calls this one. Default: the
    /// user `verify` returns, with no token fields.
    fn verify_caller(&self, bearer: &str) -> Result<Caller> {
        self.verify(bearer).map(Caller::user)
    }
}

/// Tells Macro when a connection changes (a signed webhook in production).
#[async_trait]
pub trait Events: Send + Sync {
    async fn publish(&self, event: Event);
}

#[async_trait]
pub trait Audit: Send + Sync {
    async fn record(&self, entry: AuditEntry);
}

pub trait Clock: Send + Sync {
    /// Seconds since the Unix epoch.
    fn now(&self) -> u64;
}

/// Every random value the core uses. Seeded in tests so failures replay.
pub trait Ids: Send + Sync {
    fn connection_id(&self) -> ConnectionId;
    fn session_id(&self) -> SessionId;
    /// URL-safe random string of at least `bytes` bytes of entropy (OAuth
    /// `state`, PKCE verifiers).
    fn token(&self, bytes: usize) -> String;
}
