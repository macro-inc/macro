//! The OAuth flow's ports: its repository, the locks it takes, and the
//! vendors' OAuth servers.

use chrono::{DateTime, Utc};
use connect_registry::{ApiOAuth, Revocation};
use uuid::Uuid;

use crate::domain::{
    Envelope,
    funnel::{FunnelEvent, FunnelRow},
};
use connect_core::domain::{Error, Grant};

use super::models::{
    ApiExchange, ApiKeyCheck, Authorization, Client, ConnectedTenant, CustomerAppRecord,
    CustomerClientRecord, DeletedGrant, DueGrant, LockedGrantRecord, Metadata, OAuthClientRecord,
    OAuthState, RefreshError, RevokeError, SealedSlackBot, Session, TakenState, TenantClientRecord,
};

/// A DCR client under its register-once lock, until committed.
// `async_trait`, not a native async trait: the repository hands these out
// boxed and services hold the ports as `Arc<dyn ..>`, which needs an
// object-safe trait.
#[async_trait::async_trait]
pub trait LockedClient: Send {
    /// The client registered for this lock's issuer, callback and scopes.
    async fn get(&mut self) -> Result<Option<OAuthClientRecord>, Error>;
    /// Stores the client, replacing any stored for this issuer and callback.
    async fn upsert(&mut self, client: OAuthClientRecord) -> Result<(), Error>;
    /// Releases the lock, keeping what was saved.
    async fn commit(self: Box<Self>) -> Result<(), Error>;
}

/// A connection's grant under its lock, so one refresh runs at a time.
// `async_trait`, not a native async trait: the repository hands these out
// boxed and services hold the ports as `Arc<dyn ..>`, which needs an
// object-safe trait.
#[async_trait::async_trait]
pub trait LockedGrant: Send {
    /// The grant as read when locked.
    fn record(&self) -> &LockedGrantRecord;
    /// The DCR client `client_id` at `issuer`, with the callback it was
    /// registered for.
    async fn client(
        &mut self,
        issuer: &str,
        client_id: &str,
    ) -> Result<Option<(String, OAuthClientRecord)>, Error>;
    /// The user's own app's client secret, sealed.
    async fn customer_app_secret(
        &mut self,
        app_id: &str,
        client_id: &str,
    ) -> Result<Option<Envelope>, Error>;
    /// The customer's own client the grant came from.
    async fn customer_client(
        &mut self,
        customer_id: Uuid,
        app_id: &str,
        client_id: &str,
    ) -> Result<Option<CustomerClientRecord>, Error>;
    /// The vendor account the user connected.
    async fn tenant(
        &mut self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<ConnectedTenant>, Error>;
    /// The account's own client the grant came from.
    async fn tenant_client(
        &mut self,
        customer_id: Uuid,
        app_id: &str,
        tenant: &str,
        client_id: &str,
    ) -> Result<Option<TenantClientRecord>, Error>;
    /// Stores a refreshed grant and its scopes.
    async fn save(&mut self, envelope: &Envelope, scopes: &[String]) -> Result<(), Error>;
    /// Moves the grant's `refresh_by` to `at`, unless it's due sooner: the
    /// keep-alive sweep refreshes it then.
    async fn retry_by(&mut self, at: DateTime<Utc>) -> Result<(), Error>;
    /// Marks the connection needs_reauth, with why when Connect knows
    /// (`REAUTH_*` in `domain`).
    async fn needs_reauth(&mut self, reason: Option<&str>) -> Result<(), Error>;
    /// Releases the lock, keeping what was saved.
    async fn commit(self: Box<Self>) -> Result<(), Error>;
}

/// A connection a callback is storing, locked until committed.
// `async_trait`, not a native async trait: the repository hands these out
// boxed and services hold the ports as `Arc<dyn ..>`, which needs an
// object-safe trait.
#[async_trait::async_trait]
pub trait PendingConnection: Send {
    /// The connection's id, new or kept.
    fn id(&self) -> Uuid;
    /// Stores the consent's grant, sealed, and the state it came from.
    async fn save(
        &mut self,
        state: &OAuthState,
        grant: &Grant,
        envelope: &Envelope,
    ) -> Result<(), Error>;
    /// Stores the bot this consent installed, or with `None` drops any an
    /// older consent left, so a stale bot never outlives a new consent.
    async fn save_slack_bot(&mut self, bot: Option<&SealedSlackBot>) -> Result<(), Error>;
    /// Records which vendor user this consent was (a digest), or with `None`
    /// that Connect can't tell, replacing what an older consent left.
    async fn save_vendor_account(&mut self, account: Option<&str>) -> Result<(), Error>;
    /// Takes the API key pasted with this connect session, sealed under
    /// its session's context; it leaves the session either way.
    async fn take_api_key(&mut self, session_token: &str) -> Result<Option<Envelope>, Error>;
    /// Stores the user's API key as their `row_app_id` connection, sealed for
    /// `connection_id`, replacing any older one.
    async fn save_api_key(
        &mut self,
        state: &OAuthState,
        row_app_id: &str,
        connection_id: Uuid,
        envelope: &Envelope,
    ) -> Result<(), Error>;
    /// Releases the lock, keeping what was saved.
    async fn commit(self: Box<Self>) -> Result<(), Error>;
}

/// The OAuth flow's storage: sessions, states, clients, grants and the
/// connect funnel.
// `async_trait`, not a native async trait: the repository hands these out
// boxed and services hold the ports as `Arc<dyn ..>`, which needs an
// object-safe trait.
#[async_trait::async_trait]
pub trait OAuthRepository: Send + Sync {
    /// The customer's allowed redirect origins.
    async fn allowed_origins(&self, customer_id: Uuid) -> Result<Vec<String>, Error>;
    /// Whether the customer signed up on its own.
    async fn self_serve(&self, customer_id: Uuid) -> Result<bool, Error>;
    /// The customer's own client for `app_id`: the one named, or the
    /// current one.
    async fn customer_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        client_id: Option<&str>,
    ) -> Result<Option<CustomerClientRecord>, Error>;
    /// The customer's current own clients: app id, client id, when stored.
    async fn customer_clients(
        &self,
        customer_id: Uuid,
    ) -> Result<Vec<(String, String, DateTime<Utc>)>, Error>;
    /// Stores the customer's own client for `app_id`, replacing the
    /// current one. When it was stored.
    async fn save_customer_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        client_id: &str,
        secret: &Envelope,
    ) -> Result<DateTime<Utc>, Error>;
    /// Retires the customer's own client for `app_id`.
    async fn delete_customer_client(&self, customer_id: Uuid, app_id: &str) -> Result<(), Error>;
    /// Stores a new connect session.
    async fn create_session(&self, session: &Session) -> Result<(), Error>;
    /// The unexpired, unused session with this token.
    async fn get_session(&self, token: &str) -> Result<Option<Session>, Error>;
    /// Records the vendor account chosen in the session.
    async fn save_session_tenant(&self, token: &str, tenant: &str) -> Result<(), Error>;
    /// Whether the state's connection is active since the state was made:
    /// a reused state whose connect went through.
    async fn connection_active_since(&self, state: &OAuthState) -> Result<bool, Error>;
    /// Stores a consent's state, until its callback takes it.
    async fn save_state(&self, state: &OAuthState) -> Result<(), Error>;
    /// The user's own app for `app_id`.
    async fn customer_app(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<CustomerAppRecord>, Error>;
    /// The sealed secret of the user's own app `client_id`.
    async fn customer_app_secret(
        &self,
        app_id: &str,
        client_id: &str,
    ) -> Result<Option<Envelope>, Error>;
    /// Stores the user's own app for `app_id`, replacing any before.
    async fn save_customer_app(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        record: &CustomerAppRecord,
    ) -> Result<(), Error>;
    /// The vendor account the user last connected, for an app with a tenant.
    async fn tenant(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<ConnectedTenant>, Error>;
    /// The account's own client: the one named, or the newest.
    async fn tenant_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        tenant: &str,
        client_id: Option<&str>,
    ) -> Result<Option<TenantClientRecord>, Error>;
    /// The client an admin entered in this connect session, not yet proven by
    /// a consent.
    async fn tenant_client_setup(&self, token: &str) -> Result<Option<TenantClientRecord>, Error>;
    /// Holds the client an admin entered with the session.
    async fn save_tenant_client_setup(
        &self,
        token: &str,
        record: &TenantClientRecord,
    ) -> Result<(), Error>;
    /// The API key the user pasted in this connect session, not yet proven
    /// by a consent.
    async fn api_key_setup(&self, token: &str) -> Result<Option<Envelope>, Error>;
    /// Holds the key with the session, replacing one pasted before. A
    /// session that expired or was used is `InvalidState`.
    async fn save_api_key_setup(&self, token: &str, envelope: &Envelope) -> Result<(), Error>;
    /// Takes a callback's state, so it is used once.
    async fn take_state(&self, state: &str) -> Result<Option<TakenState>, Error>;
    /// Reads a client by id without taking the register-once lock, with the
    /// callback it was registered for: a grant outlives its host.
    async fn get_client(
        &self,
        issuer: &str,
        client_id: &str,
    ) -> Result<Option<(String, OAuthClientRecord)>, Error>;
    /// Locks the DCR client registered for this callback with exactly these
    /// scopes (space-separated): vendors may grant no more than a client was
    /// registered for.
    async fn lock_client(
        &self,
        issuer: &str,
        redirect_uri: &str,
        scopes: &str,
    ) -> Result<Box<dyn LockedClient>, Error>;
    /// Locks the state's connection, new or existing, for its callback.
    async fn lock_connection(
        &self,
        state: &OAuthState,
    ) -> Result<Box<dyn PendingConnection>, Error>;
    /// Locks the user's grant for `app_id`; `None` without a connection.
    async fn lock_grant(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<Box<dyn LockedGrant>>, Error>;
    /// Active connections whose grant is past its `refresh_by` at `now`,
    /// the most overdue first, at most `limit`.
    async fn grants_due_refresh(
        &self,
        now: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<DueGrant>, Error>;
    /// Replaces the customer's allowed redirect origins. Whether the
    /// customer exists.
    async fn set_redirect_origins(
        &self,
        customer_id: Uuid,
        origins: &[String],
    ) -> Result<bool, Error>;
    /// Deletes the app's connection rows, or returns `None` if it has none.
    /// Serialized per user, so of two disconnects on one client, the later one
    /// sees it's the last.
    async fn delete_connection(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        group: &[String],
    ) -> Result<Option<Vec<DeletedGrant>>, Error>;
    /// The bot stored with the user's connection to `app_id`.
    async fn slack_bot(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<SealedSlackBot>, Error>;
    /// Forgets the Slack bot stored with the connection.
    async fn delete_slack_bot(&self, connection_id: Uuid) -> Result<(), Error>;
    /// Marks needs_reauth, with `reason`, every other active connection of
    /// this connection's customer and app from the same known vendor
    /// account: the vendor ended their grants when this one's consent went
    /// through. How many it marked.
    async fn replace_account_connections(
        &self,
        connection_id: Uuid,
        reason: &str,
    ) -> Result<u64, Error>;
    /// Records a step of the connect funnel (`domain::funnel`).
    async fn record_funnel(&self, event: &FunnelEvent<'_>) -> Result<(), Error>;
    /// Records `detail` as the first tool call of the attempt whose install
    /// made the user's connection to `app_id`. Nothing when that attempt has
    /// one already, or the connection has no recorded install.
    async fn record_first_tool_call(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        detail: &str,
    ) -> Result<(), Error>;
    /// Every step of every attempt at `app_id` that started in
    /// `[from, to)`, one customer's when given, in the order recorded.
    async fn funnel_rows(
        &self,
        app_id: &str,
        customer_id: Option<Uuid>,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<FunnelRow>, Error>;
}

/// Vendors' OAuth servers and token endpoints.
// `async_trait`, not a native async trait: the repository hands these out
// boxed and services hold the ports as `Arc<dyn ..>`, which needs an
// object-safe trait.
#[async_trait::async_trait]
pub trait OAuthProvider: Send + Sync {
    /// The authorization server metadata behind a vendor's MCP server.
    async fn discover(&self, server_url: &str) -> Result<Metadata, Error>;
    /// Registers a client dynamically (DCR) for this callback and scopes.
    async fn register(
        &self,
        server_url: &str,
        redirect_uri: &str,
        scopes: &[String],
    ) -> Result<Client, Error>;
    /// Where to send the user for consent, with a new state and verifier.
    async fn authorize(
        &self,
        server_url: &str,
        redirect_uri: &str,
        client: &Client,
        scopes: &[String],
    ) -> Result<Authorization, Error>;
    /// Trades a code for a grant at the MCP server's authorization server.
    async fn exchange(
        &self,
        server_url: &str,
        redirect_uri: &str,
        client: &Client,
        verifier: &str,
        code: &str,
        requested_scopes: &[String],
    ) -> Result<ApiExchange, Error>;
    /// Refreshes a grant from the MCP server's authorization server.
    async fn refresh(
        &self,
        server_url: &str,
        redirect_uri: &str,
        client: &Client,
        grant: &Grant,
    ) -> Result<Grant, RefreshError>;
    /// True when the vendor's authorization endpoint refuses this URL's
    /// client outright, as it does for a DCR client it has since deleted.
    async fn rejects_client(&self, authorization_url: &str) -> bool;
    /// Trades a code from the vendor's regular OAuth app flow for a grant,
    /// and the bot Slack's combined install adds.
    async fn api_exchange(
        &self,
        api: &ApiOAuth,
        redirect_uri: &str,
        client: &Client,
        code: &str,
    ) -> Result<ApiExchange, Error>;
    /// Refreshes a grant from the vendor's regular OAuth app flow.
    async fn api_refresh(
        &self,
        api: &ApiOAuth,
        client: &Client,
        grant: &Grant,
    ) -> Result<Grant, RefreshError>;
    /// Sends `GET check_url` with the key as its bearer token. Never logs the
    /// key, and follows no redirect.
    async fn check_api_key(&self, check_url: &str, key: &str) -> ApiKeyCheck;
    /// Asks the vendor to revoke a grant, the way `style` says. `client` is
    /// the grant's OAuth client, when it could be found.
    async fn revoke(
        &self,
        style: Revocation,
        revocation_url: &str,
        grant: &Grant,
        client: Option<&Client>,
    ) -> Result<(), RevokeError>;
}
