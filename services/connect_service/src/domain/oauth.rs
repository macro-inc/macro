use std::{collections::HashMap, sync::Arc};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Duration, Utc};
use connect_registry::{
    Access, ApiOAuth, App, Byo, ClientRegistration, OrgAllowlist, OrgSetup, Revocation, Revokes,
    Status,
};
use rand::RngCore as _;
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

use super::{
    ApiLeg, ConnectionStatus, Envelope, Error, Grant, GrantCipher, REAUTH_REPLACED_BY_NEW_CONSENT,
    REAUTH_VENDOR_REJECTED, StoredGrant,
    funnel::{FunnelEvent, FunnelReport, FunnelRow, FunnelStep, attempt_id},
    vendor::{self, Patience, Retry, retry_as_asked},
};

const SESSION_LIFETIME: Duration = Duration::minutes(10);
const REFRESH_WINDOW: Duration = Duration::seconds(60);
/// Where a callback sends the user, and what its span logs as the outcome.
struct CallbackEnd {
    redirect: String,
    traceparent: Option<String>,
    outcome: &'static str,
}

/// A connection whose grant must be refreshed before its refresh token ends.
pub struct DueGrant {
    pub customer_id: Uuid,
    pub user_id: String,
    pub app_id: String,
}

/// How many due grants one sweep refreshes; the rest wait for the next.
const IDLE_REFRESH_BATCH: i64 = 100;
/// How soon a grant whose refresh the vendor failed is tried again by the
/// keep-alive sweep. A failure with no answer may still have rotated the
/// refresh token at the vendor, and Atlassian takes the old one back only
/// within its ten-minute reuse interval: the next try has to land inside it.
const UNSETTLED_RETRY: Duration = Duration::seconds(60);

/// The longest a request waits on a refresh its vendor keeps failing, every
/// try included: each try is cut off here. Under the 30 s Macro's Connect
/// clients wait for an answer, with room for the call the grant is for.
pub(crate) const REFRESH_DEADLINE: std::time::Duration = std::time::Duration::from_secs(20);
/// The least time a new refresh try is started with.
const SHORTEST_REFRESH_TRY: std::time::Duration = std::time::Duration::from_secs(2);
#[cfg(not(test))]
const REFRESH_BACKOFF: [std::time::Duration; 3] = [
    std::time::Duration::from_millis(250),
    std::time::Duration::from_secs(1),
    std::time::Duration::from_secs(2),
];
/// Tests count the tries, not the pauses.
#[cfg(test)]
const REFRESH_BACKOFF: [std::time::Duration; 3] = [
    std::time::Duration::from_millis(10),
    std::time::Duration::from_millis(40),
    std::time::Duration::from_millis(80),
];
/// How long a refresh someone's request waits on keeps trying a vendor that
/// fails: four tries, a Retry-After honoured whenever its try still fits
/// before [`REFRESH_DEADLINE`]. Exa's token endpoint answered two tries five
/// seconds apart with 429s (2026-12-01), and Google's took ten seconds to
/// answer with a 500 (2026-11-25): the shared [`vendor::PATIENCE`] had no
/// try left for either, and the next refresh a minute on worked.
pub(crate) const REFRESH_PATIENCE: Patience = Patience {
    backoff: &REFRESH_BACKOFF,
    last_start: REFRESH_DEADLINE.saturating_sub(SHORTEST_REFRESH_TRY),
    longest_wait: REFRESH_DEADLINE,
};

/// Who is waiting on a refresh, which says how long it keeps trying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefreshFor {
    /// A request: [`REFRESH_PATIENCE`], done by [`REFRESH_DEADLINE`].
    Request,
    /// The keep-alive sweep, which refreshes grant after grant and tries a
    /// failed one again a minute on: [`vendor::PATIENCE`], so one vendor
    /// that fails can't hold the rest past a reuse interval.
    Sweep,
}

#[derive(Clone)]
pub struct Client {
    pub id: String,
    pub secret: Option<Zeroizing<String>>,
    pub kind: ClientRegistration,
}

/// A previous public host that still serves, and the apps whose vendor knows
/// only its callback. Those apps keep sending it until their console changes.
#[derive(Clone)]
pub struct LegacyHost {
    pub url: Url,
    pub callback_apps: Vec<String>,
}

/// What the setup page needs for an app connected through the user's own app.
pub struct CustomerAppSetup {
    pub manifest_url: String,
    pub stored_client_id: Option<String>,
}

/// What the page before the vendor needs for an app its org's admin must set up.
pub struct RequiredOrgSetup {
    pub app_name: String,
    pub setup: OrgSetup,
    pub allowlist_url: Option<String>,
}

/// What the connect page needs for an app whose address differs per account.
pub struct TenantSetup {
    pub app_name: String,
    pub label: String,
    pub help: String,
    pub stored: Option<String>,
    /// The app's accounts can bring their own OAuth client and connection.
    pub byo: bool,
    /// The values it takes, with what each is called, when it's picked from a
    /// list; empty when it's typed.
    pub choices: Vec<(String, String)>,
    /// What this connect session already chose.
    pub chosen: Option<String>,
}

/// What the connect page needs to take an account's own OAuth client and MCP
/// connection from its admin.
pub struct TenantClientSetup {
    pub app_name: String,
    /// The tenant's MCP address; the connection URL is this plus an id.
    pub mcp_url: String,
    pub setup: OrgSetup,
    pub allowlist_url: Option<String>,
    /// The client the account already connects through.
    pub stored_client_id: Option<String>,
}

/// What the connect page needs to take the user's own key for an app whose
/// API takes only keys.
pub struct ApiKeySetup {
    pub app_name: String,
    pub label: String,
    pub help: String,
    pub settings_url: String,
    pub prefix: Option<String>,
}

/// What the vendor answered a pasted API key with.
#[derive(Debug, PartialEq, Eq)]
pub enum ApiKeyCheck {
    /// A 2xx: the key works.
    Accepted,
    /// A 401 or 403: the vendor refuses the key.
    Refused,
    /// Anything else, or no answer: the key's worth is unknown.
    Failed,
}

/// A vendor account's own OAuth client and the MCP connection made on it.
pub struct TenantClientRecord {
    pub client_id: String,
    pub mcp_url: String,
    pub secret: Envelope,
}

/// The vendor account a user connected.
pub struct ConnectedTenant {
    pub tenant: String,
    /// The account's own connection URL, when the grant was made for one.
    pub mcp_url: Option<String>,
}

pub struct CustomerAppRecord {
    pub client_id: String,
    pub secret: Envelope,
}

/// A company's registered client; replaced rows remain available to old grants.
pub struct CustomerClientRecord {
    pub client_id: String,
    pub secret: Envelope,
}

pub struct Metadata {
    pub issuer: String,
    pub supports_cimd: bool,
    pub supports_dcr: bool,
}

pub struct Authorization {
    pub url: String,
    pub state: String,
    pub verifier: Zeroizing<String>,
}

pub struct Session {
    pub token: String,
    pub customer_id: Uuid,
    pub user_id: String,
    pub app_id: String,
    pub redirect_url: String,
    pub expires_at: DateTime<Utc>,
    pub traceparent: Option<String>,
    pub tenant: Option<String>,
}

pub struct OAuthState {
    pub state: String,
    pub customer_id: Uuid,
    pub user_id: String,
    pub app_id: String,
    pub redirect_url: String,
    pub client_id: String,
    pub issuer: String,
    pub kind: ClientRegistration,
    pub verifier: Envelope,
    pub expires_at: DateTime<Utc>,
    pub traceparent: Option<String>,
    pub tenant: Option<String>,
    pub session_token: Option<String>,
    pub created_at: DateTime<Utc>,
}

pub enum TakenState {
    Valid(OAuthState),
    Expired(OAuthState),
    Reused(OAuthState),
}

pub struct OAuthClientRecord {
    pub id: String,
    pub secret: Option<Envelope>,
}

pub struct LockedGrantRecord {
    pub stored: StoredGrant,
    pub needs_reauth: bool,
    pub scopes: Vec<String>,
    pub issuer: Option<String>,
    pub client_id: Option<String>,
    pub kind: Option<ClientRegistration>,
}

/// A grant whose connection a disconnect just deleted.
pub struct DeletedGrant {
    pub connection_id: Uuid,
    pub envelope: Envelope,
    /// The user has another live connection on this grant's OAuth client:
    /// revoking kills the vendor's whole grant for that client, every scope,
    /// so while this holds the vendor's grant has to stay.
    pub client_shared: bool,
    /// Someone's live connection in the grant's revocation group is the same
    /// vendor user, or one Connect can't tell: where a revoke kills the vendor
    /// user's whole grant (`revokes = "grant"`), the vendor's grant has to
    /// stay while this holds.
    pub account_shared: bool,
    /// The OAuth client the grant came from, which some vendors' revocation
    /// endpoints authenticate.
    pub issuer: Option<String>,
    pub client_id: Option<String>,
    pub kind: Option<ClientRegistration>,
}

/// What came of a disconnect.
pub struct Disconnected {
    pub vendor_grant_revoked: bool,
}

/// The bot Connect's own Slack app has in the workspace a user connected:
/// what publishes their App Home. Slack gives one bot token per workspace;
/// each connection keeps the copy its own consent returned.
pub struct SlackBot {
    pub connection_id: Uuid,
    /// Slack's workspace id, `T...`.
    pub team_id: String,
    /// The connecting user's Slack id, `U...`: whose App Home it is.
    pub slack_user_id: String,
    /// The bot token, `xoxb-...`. Never logged, never shown.
    pub token: Zeroizing<String>,
}

/// Told when a Slack connection with a bot starts or ends, to keep the user's
/// App Home in Slack true. A failed publish never fails a connect or a
/// disconnect.
#[async_trait::async_trait]
pub trait SlackHome: Send + Sync {
    /// A user's Slack consent came back with a bot, now stored. Returns at
    /// once; the publish runs in the background.
    fn connected(&self, customer_id: Uuid, user_id: String);
    /// A user's Slack connection is about to be deleted; `bot` is what it
    /// has. Awaited, bounded by [`SLACK_HOME_BUDGET`], before the delete: the
    /// privacy policy lets Connect use a token only while its connection
    /// exists, so the bot's last publish happens here, never after.
    async fn disconnecting(&self, customer_id: Uuid, bot: &SlackBot);
}

/// The longest a disconnect waits on the user's Slack Home.
pub const SLACK_HOME_BUDGET: std::time::Duration = std::time::Duration::from_secs(5);

/// What a vendor API's token endpoint answered a code with.
pub struct ApiExchange {
    /// The user's grant: the connection's.
    pub grant: Grant,
    /// Slack's combined install also installed Connect's bot in the workspace.
    pub slack_install: Option<SlackInstall>,
    /// The vendor's id for the user who consented, when the answer names one:
    /// an OpenID `sub`, Slack's `team:user`. Never stored as is.
    pub account: Option<String>,
    /// The vendor's workspace the consent was for, when the answer names
    /// one: Slack's team id. What the connect funnel counts installs by.
    pub workspace: Option<String>,
}

/// The bot a Slack consent installed, not yet stored.
pub struct SlackInstall {
    pub team_id: String,
    pub slack_user_id: String,
    /// The bot token, `xoxb-...`. Never logged, never shown.
    pub token: Zeroizing<String>,
}

/// A connection's Slack bot as stored: its token sealed like a grant, under a
/// context of its own.
pub struct SealedSlackBot {
    pub connection_id: Uuid,
    pub team_id: String,
    pub slack_user_id: String,
    pub envelope: Envelope,
}

#[async_trait::async_trait]
pub trait LockedClient: Send {
    async fn get(&mut self) -> Result<Option<OAuthClientRecord>, Error>;
    /// Stores the client, replacing any stored for this issuer and callback.
    async fn upsert(&mut self, client: OAuthClientRecord) -> Result<(), Error>;
    async fn commit(self: Box<Self>) -> Result<(), Error>;
}

#[async_trait::async_trait]
pub trait LockedGrant: Send {
    fn record(&self) -> &LockedGrantRecord;
    async fn client(
        &mut self,
        issuer: &str,
        client_id: &str,
    ) -> Result<Option<(String, OAuthClientRecord)>, Error>;
    async fn customer_app_secret(
        &mut self,
        app_id: &str,
        client_id: &str,
    ) -> Result<Option<Envelope>, Error>;
    async fn customer_client(
        &mut self,
        customer_id: Uuid,
        app_id: &str,
        client_id: &str,
    ) -> Result<Option<CustomerClientRecord>, Error>;
    async fn tenant(
        &mut self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<ConnectedTenant>, Error>;
    async fn tenant_client(
        &mut self,
        customer_id: Uuid,
        app_id: &str,
        tenant: &str,
        client_id: &str,
    ) -> Result<Option<TenantClientRecord>, Error>;
    async fn save(&mut self, envelope: &Envelope, scopes: &[String]) -> Result<(), Error>;
    /// Moves the grant's `refresh_by` to `at`, unless it's due sooner: the
    /// keep-alive sweep refreshes it then.
    async fn retry_by(&mut self, at: DateTime<Utc>) -> Result<(), Error>;
    /// Marks the connection needs_reauth, with why when Connect knows
    /// (`REAUTH_*` in `domain`).
    async fn needs_reauth(&mut self, reason: Option<&str>) -> Result<(), Error>;
    async fn commit(self: Box<Self>) -> Result<(), Error>;
}

#[async_trait::async_trait]
pub trait PendingConnection: Send {
    fn id(&self) -> Uuid;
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
    async fn commit(self: Box<Self>) -> Result<(), Error>;
}

#[async_trait::async_trait]
pub trait OAuthRepository: Send + Sync {
    async fn allowed_origins(&self, customer_id: Uuid) -> Result<Vec<String>, Error>;
    async fn self_serve(&self, customer_id: Uuid) -> Result<bool, Error>;
    async fn customer_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        client_id: Option<&str>,
    ) -> Result<Option<CustomerClientRecord>, Error>;
    async fn customer_clients(
        &self,
        customer_id: Uuid,
    ) -> Result<Vec<(String, String, DateTime<Utc>)>, Error>;
    async fn save_customer_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        client_id: &str,
        secret: &Envelope,
    ) -> Result<DateTime<Utc>, Error>;
    async fn delete_customer_client(&self, customer_id: Uuid, app_id: &str) -> Result<(), Error>;
    async fn create_session(&self, session: &Session) -> Result<(), Error>;
    async fn get_session(&self, token: &str) -> Result<Option<Session>, Error>;
    async fn save_session_tenant(&self, token: &str, tenant: &str) -> Result<(), Error>;
    async fn connection_active_since(&self, state: &OAuthState) -> Result<bool, Error>;
    async fn save_state(&self, state: &OAuthState) -> Result<(), Error>;
    async fn customer_app(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<CustomerAppRecord>, Error>;
    async fn customer_app_secret(
        &self,
        app_id: &str,
        client_id: &str,
    ) -> Result<Option<Envelope>, Error>;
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
    async fn lock_connection(
        &self,
        state: &OAuthState,
    ) -> Result<Box<dyn PendingConnection>, Error>;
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

#[async_trait::async_trait]
pub trait OAuthProvider: Send + Sync {
    async fn discover(&self, server_url: &str) -> Result<Metadata, Error>;
    async fn register(
        &self,
        server_url: &str,
        redirect_uri: &str,
        scopes: &[String],
    ) -> Result<Client, Error>;
    async fn authorize(
        &self,
        server_url: &str,
        redirect_uri: &str,
        client: &Client,
        scopes: &[String],
    ) -> Result<Authorization, Error>;
    async fn exchange(
        &self,
        server_url: &str,
        redirect_uri: &str,
        client: &Client,
        verifier: &str,
        code: &str,
        requested_scopes: &[String],
    ) -> Result<ApiExchange, Error>;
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

/// Marks states and connections that came from an app's `[api]` OAuth flow,
/// not from the MCP server's authorization server.
const API_ISSUER: &str = "connect:api";

/// Marks connections that hold a key the user pasted, from an app's
/// `[api_key]`: never refreshed, and never revoked at the vendor, whose OAuth
/// server didn't issue it.
pub(crate) const API_KEY_ISSUER: &str = "connect:api_key";

/// The longest API key Connect takes.
const MAX_API_KEY_BYTES: usize = 1024;

/// A second grant lives in its own hidden connection row, so it takes the same
/// lock and refresh as any grant. Listings skip these rows; delete takes both.
const API_ROW_SUFFIX: &str = ":api";

/// Scopes that only say who the user is: a grant from before an app asked for
/// one still does the job, so it needn't consent again. Google's `openid`,
/// added 2026-11-18 so a disconnect can tell its Google user.
const IDENTITY_SCOPES: &[&str] = &["openid"];

/// The connection row whose bot publishes a user's App Home in Slack.
const SLACK_APP_ID: &str = "slack";

/// Whether an `[api]` grant that also serves the MCP is current: issued by the
/// API's OAuth, with every scope the app asks for now but the identity ones.
/// Token export answers needs_reauth for any other.
fn api_grant_is_current(api: &ApiOAuth, issuer: Option<&str>, scopes: &[String]) -> bool {
    issuer == Some(API_ISSUER)
        && api
            .scopes
            .iter()
            .filter(|scope| !IDENTITY_SCOPES.contains(&scope.as_str()))
            .all(|scope| api.covers(scopes, scope))
}

/// The client of Connect's own app that minted a grant: the current one, or a
/// retired one Connect still holds. `None` when Connect holds neither: its
/// refresh token only refreshes with that client's credentials, so the user
/// must consent again.
fn own_app_client<'a>(
    current: Option<&'a Client>,
    retired: &'a [Client],
    client_id: &str,
) -> Option<&'a Client> {
    current
        .into_iter()
        .chain(retired)
        .find(|client| client.id == client_id)
}

/// What an active connection serves: the MCP always, and the vendor's API
/// when token export would hand over a grant for it. It reads the stored
/// grants the way `export` does, so a connection without `Api` here is one
/// whose export answers needs_reauth (or, for an app with no API in the
/// catalog, one nobody should call the API with).
///
/// - No `api` in the app's `access`: MCP only.
/// - An `[api]` grant that serves the MCP too: current per
///   `api_grant_is_current`.
/// - A separate `[api]` grant or an `[api_key]` key (Granola): the hidden
///   `<app>:api` row exists and is active.
/// - Otherwise the MCP's own grant calls the API.
pub fn connection_access(app: &App, scopes: &[String], leg: &ApiLeg) -> Vec<Access> {
    let mut access = vec![Access::Mcp];
    if !app.access.contains(&Access::Api) {
        return access;
    }
    let serves_api = match (&app.api, &app.api_key) {
        (Some(api), _) if api.serves_mcp => {
            api_grant_is_current(api, leg.issuer.as_deref(), scopes)
        }
        (Some(_), _) | (None, Some(_)) => {
            matches!(leg.api_row, Some(ConnectionStatus::Active))
        }
        (None, None) => true,
    };
    if serves_api {
        access.push(Access::Api);
    }
    access
}

fn base_app_id(app_id: &str) -> &str {
    app_id.strip_suffix(API_ROW_SUFFIX).unwrap_or(app_id)
}

#[derive(Debug, thiserror::Error)]
pub enum RefreshError {
    #[error("refresh grant rejected")]
    InvalidGrant,
    /// The vendor's token endpoint failed, not refused: no answer, a 408, a
    /// 429 or a 5xx. The grant stands, and trying again may work, but not
    /// before `retry_after` when the vendor sent one.
    #[error("vendor token endpoint unavailable")]
    Unavailable {
        retry_after: Option<std::time::Duration>,
    },
    #[error(transparent)]
    Other(Error),
}

/// Why a revocation failed. Goes in logs, so it never carries a vendor's body.
#[derive(Debug, thiserror::Error)]
pub enum RevokeError {
    #[error("vendor answered {0}")]
    Rejected(u16),
    /// A 2xx whose body says the revocation failed: Slack's `ok: false`.
    #[error("vendor declined")]
    Declined,
    /// The vendor authenticates the client, and the grant's is unknown.
    #[error("no OAuth client to revoke with")]
    NoClient,
    #[error("vendor unreachable")]
    Unreachable,
    #[error("grant could not be opened")]
    Cipher,
}

pub struct CreatedSession {
    pub connect_url: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct OAuthService {
    repository: Arc<dyn OAuthRepository>,
    cipher: Arc<dyn GrantCipher>,
    provider: Arc<dyn OAuthProvider>,
    apps: &'static [App],
    public_url: Url,
    own_apps: Arc<HashMap<String, Client>>,
    retired_own_apps: Arc<HashMap<String, Vec<Client>>>,
    legacy_host: Option<LegacyHost>,
    slack_home: Option<Arc<dyn SlackHome>>,
    whole_grants_shared_with: Option<String>,
}

impl OAuthService {
    pub fn new(
        repository: Arc<dyn OAuthRepository>,
        cipher: Arc<dyn GrantCipher>,
        provider: Arc<dyn OAuthProvider>,
        apps: &'static [App],
        public_url: Url,
        own_apps: HashMap<String, Client>,
    ) -> Self {
        Self {
            repository,
            cipher,
            provider,
            apps,
            public_url,
            own_apps: Arc::new(own_apps),
            retired_own_apps: Arc::default(),
            legacy_host: None,
            slack_home: None,
            whole_grants_shared_with: None,
        }
    }

    /// Names the deployment that uses this one's vendor apps too. A revoke
    /// that ends the vendor user's whole grant (`revokes = "grant"`) would
    /// end that user's connections there, which this one can't see, so a
    /// disconnect here leaves those grants at the vendor. Dev shares
    /// Google's project and Slack's and Meta's apps with prod; Google's
    /// revoke of one refresh token ends every other one the same user gave
    /// the same client (live, 2026-11-18).
    pub fn with_whole_grants_shared_with(mut self, other: Option<String>) -> Self {
        self.whole_grants_shared_with = other;
        self
    }

    /// An app's earlier OAuth clients, by app id: grants they minted refresh
    /// with them until the user consents again on the current one (a vendor
    /// refuses a refresh token sent with another client's credentials).
    pub fn with_retired_own_apps(mut self, retired: HashMap<String, Vec<Client>>) -> Self {
        self.retired_own_apps = Arc::new(retired);
        self
    }

    /// Keeps users' Slack App Homes in step with their connections.
    pub fn with_slack_home(mut self, slack_home: Arc<dyn SlackHome>) -> Self {
        self.slack_home = Some(slack_home);
        self
    }

    /// The Slack bot stored with this user's `slack` connection, if its
    /// consent installed one. Connections from before the bot, or through a
    /// customer's own Slack app without one, have none.
    pub async fn slack_bot(
        &self,
        customer_id: Uuid,
        user_id: &str,
    ) -> Result<Option<SlackBot>, Error> {
        let Some(sealed) = self
            .repository
            .slack_bot(customer_id, user_id, SLACK_APP_ID)
            .await?
        else {
            return Ok(None);
        };
        let mut opened = self
            .cipher
            .open(
                customer_id,
                slack_bot_context(sealed.connection_id),
                &sealed.envelope,
            )
            .await?;
        Ok(Some(SlackBot {
            connection_id: sealed.connection_id,
            team_id: sealed.team_id,
            slack_user_id: sealed.slack_user_id,
            token: Zeroizing::new(std::mem::take(&mut opened.access_token)),
        }))
    }

    /// Drops a connection's stored bot: Slack said its token is dead (the app
    /// was uninstalled from the workspace).
    pub async fn forget_slack_bot(&self, connection_id: Uuid) -> Result<(), Error> {
        self.repository.delete_slack_bot(connection_id).await
    }

    pub fn with_legacy_host(mut self, legacy_host: Option<LegacyHost>) -> Self {
        self.legacy_host = legacy_host;
        self
    }

    fn app(&self, app_id: &str) -> Result<&App, Error> {
        self.apps
            .iter()
            .find(|app| app.id.as_str() == app_id && app.status == Status::Live)
            .ok_or(Error::InvalidRequest("app_not_live"))
    }

    /// The app's MCP server for this user: an app with a tenant needs the one
    /// they entered on the connect page. `locked` is a grant lock already
    /// held: the read goes through it rather than a second pool connection,
    /// which concurrent refreshes would starve.
    async fn server_url(
        &self,
        app: &App,
        customer_id: Uuid,
        user_id: &str,
        locked: Option<&mut dyn LockedGrant>,
    ) -> Result<String, Error> {
        if app.tenant.is_none() {
            return Ok(app.mcp_url.clone());
        }
        let tenant = match locked {
            Some(locked) => locked.tenant(customer_id, user_id, app.id.as_str()).await?,
            None => {
                self.repository
                    .tenant(customer_id, user_id, app.id.as_str())
                    .await?
            }
        };
        // A connection made before the app asked for a tenant has none stored.
        let Some(tenant) = tenant else {
            return app
                .legacy_tenant()
                .map(|legacy| app.mcp_url_for(Some(legacy)))
                .ok_or(Error::InvalidRequest("tenant_required"));
        };
        let base = app.mcp_url_for(Some(&tenant.tenant));
        // Stored only after `byo_url` passed it; checked again because the
        // user's token goes wherever this says.
        Ok(tenant
            .mcp_url
            .filter(|url| url.starts_with(&format!("{base}/")))
            .unwrap_or(base))
    }

    /// The account's own client for a connect attempt: what its admin entered
    /// in this session, else what the account already connects through.
    async fn attempt_tenant_client(
        &self,
        app: &App,
        customer_id: Uuid,
        tenant: &str,
        session_token: Option<&str>,
        client_id: Option<&str>,
    ) -> Result<Option<TenantClientRecord>, Error> {
        if byo(app).is_none() {
            return Ok(None);
        }
        if let Some(token) = session_token
            && let Some(setup) = self.repository.tenant_client_setup(token).await?
            && client_id.is_none_or(|id| id == setup.client_id)
        {
            return Ok(Some(setup));
        }
        self.repository
            .tenant_client(customer_id, app.id.as_str(), tenant, client_id)
            .await
    }

    async fn open_tenant_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        tenant: &str,
        record: &TenantClientRecord,
    ) -> Result<Client, Error> {
        let mut secret = self
            .cipher
            .open(
                customer_id,
                tenant_client_context(app_id, tenant, &record.client_id),
                &record.secret,
            )
            .await?;
        Ok(Client {
            id: record.client_id.clone(),
            secret: Some(Zeroizing::new(std::mem::take(&mut secret.access_token))),
            kind: ClientRegistration::CustomerApp,
        })
    }

    async fn open_customer_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        record: &CustomerClientRecord,
    ) -> Result<Client, Error> {
        let mut secret = self
            .cipher
            .open(
                customer_id,
                customer_client_context(app_id, &record.client_id),
                &record.secret,
            )
            .await?;
        Ok(Client {
            id: record.client_id.clone(),
            secret: Some(Zeroizing::new(std::mem::take(&mut secret.access_token))),
            kind: ClientRegistration::CustomerApp,
        })
    }

    fn customer_client_app(&self, app_id: &str) -> Result<&App, Error> {
        let app = self
            .apps
            .iter()
            .find(|app| app.id.as_str() == app_id && app.status == Status::Live)
            .ok_or(Error::NotFound)?;
        if app.client_registration == ClientRegistration::ApiKey
            || byo(app).is_some()
            || (app.client_registration != ClientRegistration::OwnApp && app.api.is_none())
        {
            return Err(Error::Conflict("client_not_supported"));
        }
        Ok(app)
    }

    pub async fn register_customer_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        client_id: &str,
        client_secret: &str,
    ) -> Result<DateTime<Utc>, Error> {
        self.customer_client_app(app_id)?;
        if client_id.trim().is_empty()
            || client_secret.trim().is_empty()
            || client_id.contains('\0')
            || client_secret.contains('\0')
        {
            return Err(Error::InvalidRequest("invalid_client"));
        }
        let secret = Grant {
            access_token: client_secret.to_owned(),
            refresh_token: None,
            token_type: "client_secret".into(),
            expires_at: None,
            scopes: vec![],
            refresh_by: None,
        };
        let envelope = self
            .cipher
            .seal(
                customer_id,
                customer_client_context(app_id, client_id),
                &secret,
            )
            .await?;
        self.repository
            .save_customer_client(customer_id, app_id, client_id, &envelope)
            .await
    }

    pub async fn list_customer_clients(
        &self,
        customer_id: Uuid,
    ) -> Result<Vec<(String, String, DateTime<Utc>)>, Error> {
        self.repository.customer_clients(customer_id).await
    }

    pub async fn delete_customer_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
    ) -> Result<(), Error> {
        self.customer_client_app(app_id)?;
        self.repository
            .delete_customer_client(customer_id, app_id)
            .await
    }

    async fn require_customer_client(&self, customer_id: Uuid, app: &App) -> Result<(), Error> {
        if byo(app).is_none()
            && (app.client_registration == ClientRegistration::OwnApp || app.api.is_some())
            && self.repository.self_serve(customer_id).await?
            && self
                .repository
                .customer_client(customer_id, app.id.as_str(), None)
                .await?
                .is_none()
        {
            return Err(Error::Conflict("own_client_required"));
        }
        Ok(())
    }

    fn route_url(&self, path: &str) -> String {
        let mut url = self.public_url.clone();
        url.set_path(&format!(
            "{}{path}",
            self.public_url.path().trim_end_matches('/')
        ));
        url.to_string()
    }

    pub(crate) fn callback_url(&self, app_id: &str) -> String {
        match &self.legacy_host {
            Some(legacy) if legacy.callback_apps.iter().any(|id| id == app_id) => {
                let mut url = legacy.url.clone();
                url.set_path("/v1/oauth/callback");
                url.to_string()
            }
            _ => self.route_url("/v1/oauth/callback"),
        }
    }

    /// What an org's admin adds at the vendor for this deployment.
    pub fn allowlist_url(&self, kind: OrgAllowlist) -> String {
        match kind {
            OrgAllowlist::Callback => self.route_url("/v1/oauth/callback"),
            OrgAllowlist::Host => format!("{}/**", self.public_url.origin().ascii_serialization()),
        }
    }

    pub fn client_metadata_url(&self) -> String {
        self.route_url("/v1/oauth/client-metadata.json")
    }

    /// The redirect URI a consent to `app` through a `kind` client sends, and
    /// its code exchange repeats. A DCR client of an app with a client per
    /// customer has the customer's own callback, so it is the customer's own
    /// client (DCR clients are kept per issuer and callback).
    pub(crate) fn redirect_uri(
        &self,
        app: &App,
        customer_id: Uuid,
        kind: ClientRegistration,
    ) -> String {
        let legacy = self
            .legacy_host
            .as_ref()
            .is_some_and(|legacy| legacy.callback_apps.iter().any(|id| id == app.id.as_str()));
        if kind == ClientRegistration::Dcr && app.client_per_customer() && !legacy {
            self.route_url(&format!(
                "/v1/oauth/callback/{}",
                client_partition(customer_id)
            ))
        } else {
            self.callback_url(app.id.as_str())
        }
    }

    /// The CIMD client id a consent to `app` for this customer names: the
    /// customer's own metadata document where the app has a client per customer,
    /// else the deployment's one.
    fn cimd_client_id(&self, app: &App, customer_id: Uuid) -> String {
        if app.client_per_customer() {
            self.route_url(&format!(
                "/v1/oauth/clients/{}/client-metadata.json",
                client_partition(customer_id)
            ))
        } else {
            self.client_metadata_url()
        }
    }

    /// A customer's metadata document URL ([`client_partition`]) for the
    /// host it's fetched from, as [`client_metadata_url_for_host`](Self::client_metadata_url_for_host).
    pub fn partition_metadata_url_for_host(&self, host: Option<&str>, partition: &str) -> String {
        let path = format!("/v1/oauth/clients/{partition}/client-metadata.json");
        match &self.legacy_host {
            Some(legacy) if host.is_some() && legacy.url.host_str() == host => {
                let mut url = legacy.url.clone();
                url.set_path(&path);
                url.to_string()
            }
            _ => self.route_url(&path),
        }
    }

    /// The metadata document's own URL for the host it's fetched from. CIMD
    /// requires the two to match, and old grants name the old host's URL.
    pub fn client_metadata_url_for_host(&self, host: Option<&str>) -> String {
        match &self.legacy_host {
            Some(legacy) if host.is_some() && legacy.url.host_str() == host => {
                let mut url = legacy.url.clone();
                url.set_path("/v1/oauth/client-metadata.json");
                url.to_string()
            }
            _ => self.client_metadata_url(),
        }
    }

    /// This deployment's public URL, without a trailing slash.
    pub fn public_base(&self) -> &str {
        self.public_url.as_str().trim_end_matches('/')
    }

    pub fn public_path(&self) -> &str {
        self.public_url.path().trim_end_matches('/')
    }

    #[tracing::instrument(name = "connect.session.create", skip_all, fields(customer_id = %customer_id, app_id = %super::log_app_id(&app_id), registration_kind, outcome), err)]
    pub async fn create_session(
        &self,
        customer_id: Uuid,
        user_id: String,
        app_id: String,
        redirect_url: Option<String>,
    ) -> Result<CreatedSession, Error> {
        let result = self
            .create_session_inner(customer_id, user_id, app_id, redirect_url)
            .await;
        // Recorded once, here: tracing's log output appends every record of
        // a field, so a placeholder outcome would print beside the real one.
        tracing::Span::current().record(
            "outcome",
            match &result {
                Ok(_) => "created",
                Err(Error::InvalidRequest("redirect_origin_not_allowed")) => "redirect_denied",
                Err(_) => "error",
            },
        );
        result
    }

    async fn create_session_inner(
        &self,
        customer_id: Uuid,
        user_id: String,
        app_id: String,
        redirect_url: Option<String>,
    ) -> Result<CreatedSession, Error> {
        let app = self.app(&app_id)?;
        self.require_customer_client(customer_id, app).await?;
        tracing::Span::current().record(
            "registration_kind",
            registration_name(app.client_registration),
        );
        // Postgres text refuses NUL, so it is refused here, as bad input.
        if user_id.is_empty() || user_id.len() > 1024 || user_id.contains('\0') {
            return Err(Error::InvalidRequest("invalid_external_user_id"));
        }
        // No redirect: the user lands on Connect's own page, which needs no
        // allowlist entry because it is not the customer's to choose.
        let own_page = redirect_url.is_none();
        let redirect_url = redirect_url.unwrap_or_else(|| self.route_url("/connected"));
        if redirect_url.contains('\0') {
            return Err(Error::InvalidRequest("invalid_redirect_url"));
        }
        let redirect =
            Url::parse(&redirect_url).map_err(|_| Error::InvalidRequest("invalid_redirect_url"))?;
        if !redirect.username().is_empty()
            || redirect.password().is_some()
            || redirect
                .query_pairs()
                .any(|(name, _)| matches!(name.as_ref(), "status" | "app_id" | "reason"))
        {
            return Err(Error::InvalidRequest("invalid_redirect_url"));
        }
        let origin = redirect.origin().ascii_serialization();
        let allowed = self.repository.allowed_origins(customer_id).await?;
        if !own_page && !allowed.iter().any(|entry| entry == &origin) {
            return Err(Error::InvalidRequest("redirect_origin_not_allowed"));
        }
        let mut token_bytes = Zeroizing::new([0_u8; 32]);
        rand::rng().fill_bytes(&mut *token_bytes);
        let session = Session {
            token: URL_SAFE_NO_PAD.encode(*token_bytes),
            customer_id,
            user_id,
            app_id,
            redirect_url,
            expires_at: Utc::now() + SESSION_LIFETIME,
            traceparent: current_traceparent(),
            tenant: None,
        };
        self.repository.create_session(&session).await?;
        self.funnel(FunnelEvent {
            attempt: &attempt_id(&session.token),
            customer_id: session.customer_id,
            user_id: &session.user_id,
            app_id: &session.app_id,
            step: FunnelStep::Started,
            detail: None,
            workspace_id: None,
            connection_id: None,
        })
        .await;
        Ok(CreatedSession {
            connect_url: self.route_url(&format!("/v1/connect/{}", session.token)),
            expires_at: session.expires_at,
        })
    }

    #[tracing::instrument(
        name = "connect.authorize",
        skip_all,
        fields(app_id, registration_kind, outcome),
        err
    )]
    pub async fn authorize(&self, token: &str) -> Result<String, Error> {
        let result = self.authorize_inner(token).await;
        // Recorded once, here: tracing's log output appends every record of
        // a field, so a placeholder outcome would print beside the real one.
        tracing::Span::current().record(
            "outcome",
            if result.is_ok() {
                "redirected"
            } else {
                "error"
            },
        );
        result
    }

    async fn authorize_inner(&self, token: &str) -> Result<String, Error> {
        let traceparent = current_traceparent();
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        if let Some(parent) = &session.traceparent {
            connect_parent_span(parent);
        }
        tracing::Span::current().record("app_id", session.app_id.as_str());
        let app = self.app(&session.app_id)?;
        self.require_customer_client(session.customer_id, app)
            .await?;
        // The key comes first: a consent without one would leave a connection
        // whose token export can only answer needs_reauth.
        if app.api_key.is_some()
            && self
                .repository
                .api_key_setup(&session.token)
                .await?
                .is_none()
        {
            return Err(Error::InvalidRequest("api_key_required"));
        }
        if let Some(api) = app.api.as_ref().filter(|api| api.serves_mcp) {
            return self
                .api_authorize(
                    app,
                    api,
                    session.customer_id,
                    session.user_id,
                    session.app_id,
                    session.redirect_url,
                    traceparent,
                    Some(session.token),
                )
                .await;
        }
        let own = match &session.tenant {
            Some(tenant) => self
                .attempt_tenant_client(app, session.customer_id, tenant, Some(&session.token), None)
                .await?
                .map(|record| (tenant, record)),
            None => None,
        };
        if byo(app).is_some()
            && own.is_none()
            && app.client_registration == ClientRegistration::OwnApp
            && self.repository.self_serve(session.customer_id).await?
        {
            return Err(Error::Conflict("own_client_required"));
        }
        if own.is_none() && byo(app) == Some(Byo::Required) {
            return Err(Error::InvalidRequest("tenant_client_required"));
        }
        let server_url = if let Some((_, record)) = &own {
            record.mcp_url.clone()
        } else if let Some(tenant) = &session.tenant {
            app.mcp_url_for(Some(tenant))
        } else {
            self.server_url(app, session.customer_id, &session.user_id, None)
                .await?
        };
        let metadata = self.provider.discover(&server_url).await?;
        let mut cached = false;
        let customer_client = if own.is_none() {
            self.repository
                .customer_client(session.customer_id, app.id.as_str(), None)
                .await?
        } else {
            None
        };
        let mut client = if let Some((tenant, record)) = &own {
            self.open_tenant_client(session.customer_id, app.id.as_str(), tenant, record)
                .await?
        } else if let Some(record) = &customer_client {
            self.open_customer_client(session.customer_id, app.id.as_str(), record)
                .await?
        } else if app.customer_app {
            let record = self
                .repository
                .customer_app(session.customer_id, &session.user_id, app.id.as_str())
                .await?
                .ok_or(Error::OAuth)?;
            self.client_for(
                session.customer_id,
                ClientRegistration::CustomerApp,
                &metadata.issuer,
                app.id.as_str(),
                &record.client_id,
                None,
            )
            .await?
        } else if app.client_registration == ClientRegistration::OwnApp {
            self.own_apps
                .get(app.id.as_str())
                .cloned()
                .ok_or(Error::OAuth)?
        } else if app.client_registration == ClientRegistration::Cimd && metadata.supports_cimd {
            Client {
                id: self.cimd_client_id(app, session.customer_id),
                secret: None,
                kind: ClientRegistration::Cimd,
            }
        } else if app.client_registration == ClientRegistration::Dcr && metadata.supports_dcr {
            let redirect_uri = self.redirect_uri(app, session.customer_id, ClientRegistration::Dcr);
            let (client, was_cached) = self
                .dcr_client(app, &server_url, &metadata.issuer, &redirect_uri, None)
                .await?;
            cached = was_cached;
            client
        } else {
            return Err(Error::OAuth);
        };
        let redirect_uri = self.redirect_uri(app, session.customer_id, client.kind);
        tracing::Span::current().record("registration_kind", registration_name(client.kind));
        let mut authorization = self
            .provider
            .authorize(&server_url, &redirect_uri, &client, &app.scopes)
            .await?;
        // Vendors purge DCR clients (Supabase drops unused ones), and the
        // authorize page is where that shows: ask it once before sending the
        // user there, and register again if it no longer knows the client.
        if cached && self.provider.rejects_client(&authorization.url).await {
            tracing::warn!("vendor rejected the cached DCR client; registering a new one");
            client = self
                .dcr_client(
                    app,
                    &server_url,
                    &metadata.issuer,
                    &redirect_uri,
                    Some(&client.id),
                )
                .await?
                .0;
            authorization = self
                .provider
                .authorize(&server_url, &redirect_uri, &client, &app.scopes)
                .await?;
        }
        if !app.authorize_params.is_empty() {
            let mut url = Url::parse(&authorization.url).map_err(|_| Error::OAuth)?;
            url.query_pairs_mut().extend_pairs(&app.authorize_params);
            authorization.url = url.into();
        }
        let verifier = Grant {
            access_token: authorization.verifier.to_string(),
            refresh_token: None,
            token_type: "pkce".into(),
            expires_at: None,
            scopes: vec![],
            refresh_by: None,
        };
        let state = OAuthState {
            state: authorization.state.clone(),
            customer_id: session.customer_id,
            user_id: session.user_id,
            app_id: session.app_id,
            redirect_url: session.redirect_url,
            client_id: client.id,
            issuer: metadata.issuer,
            kind: client.kind,
            verifier: self
                .cipher
                .seal(
                    session.customer_id,
                    state_context(&authorization.state),
                    &verifier,
                )
                .await?,
            expires_at: Utc::now() + SESSION_LIFETIME,
            traceparent,
            tenant: session.tenant,
            session_token: Some(session.token),
            created_at: Utc::now(),
        };
        self.save_state(&state).await?;
        Ok(authorization.url)
    }

    /// The setup page's contents when this session's app connects through
    /// the user's own app; None for every other app.
    pub async fn customer_app_setup(&self, token: &str) -> Result<Option<CustomerAppSetup>, Error> {
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        if !app.customer_app {
            return Ok(None);
        }
        let stored = self
            .repository
            .customer_app(session.customer_id, &session.user_id, app.id.as_str())
            .await?;
        Ok(Some(CustomerAppSetup {
            manifest_url: slack_manifest_url(&app.scopes, &self.callback_url(app.id.as_str())),
            stored_client_id: stored.map(|record| record.client_id),
        }))
    }

    /// The org setup to show before sending the user to the vendor; None for an
    /// app that can't fail on it.
    pub async fn required_org_setup(&self, token: &str) -> Result<Option<RequiredOrgSetup>, Error> {
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        Ok(
            required_org_setup(app, session.tenant.as_deref()).map(|setup| RequiredOrgSetup {
                app_name: app.name.clone(),
                allowlist_url: setup.allowlist.map(|kind| self.allowlist_url(kind)),
                setup,
            }),
        )
    }

    /// The connect page's tenant field for this session's app; None for an app
    /// whose address is the same for everyone.
    pub async fn tenant_setup(&self, token: &str) -> Result<Option<TenantSetup>, Error> {
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        let Some(tenant) = &app.tenant else {
            return Ok(None);
        };
        let stored = self
            .repository
            .tenant(session.customer_id, &session.user_id, app.id.as_str())
            .await?
            .map(|connected| connected.tenant);
        Ok(Some(TenantSetup {
            app_name: app.name.clone(),
            label: tenant.label.clone(),
            help: tenant.help.clone(),
            stored,
            byo: tenant.byo.is_some(),
            choices: tenant
                .choices
                .iter()
                .map(|choice| (choice.value.clone(), choice.label.clone()))
                .collect(),
            chosen: session.tenant,
        }))
    }

    /// The page that takes an account's own client and connection from its
    /// admin, when this session has to show it: the account has none and the
    /// app needs one, or the admin asked to set one (`asked`). None otherwise.
    pub async fn tenant_client_setup(
        &self,
        token: &str,
        asked: bool,
    ) -> Result<Option<TenantClientSetup>, Error> {
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        let (Some(byo), Some(setup), Some(tenant)) = (byo(app), &app.org_setup, &session.tenant)
        else {
            return Ok(None);
        };
        let stored = self
            .repository
            .tenant_client(session.customer_id, app.id.as_str(), tenant, None)
            .await?;
        if !asked && (stored.is_some() || byo == Byo::Optional) {
            return Ok(None);
        }
        Ok(Some(TenantClientSetup {
            app_name: app.name.clone(),
            mcp_url: app.mcp_url_for(Some(tenant)),
            setup: setup.clone(),
            allowlist_url: setup.allowlist.map(|kind| self.allowlist_url(kind)),
            stored_client_id: stored.map(|record| record.client_id),
        }))
    }

    /// Holds the client and connection an admin entered with this connect
    /// session. They become the account's when a consent through them works.
    pub async fn save_tenant_client(
        &self,
        token: &str,
        connection_url: &str,
        client_id: &str,
        client_secret: &str,
    ) -> Result<(), Error> {
        const INVALID: Error = Error::InvalidRequest("invalid_tenant_client");
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        let tenant = session.tenant.as_deref().ok_or(INVALID)?;
        let mcp_url = app.byo_url(tenant, connection_url).ok_or(INVALID)?;
        let printable = |text: &str, max: usize| {
            (1..=max).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_graphic())
        };
        if !printable(client_id, 128) || !printable(client_secret, 512) {
            return Err(INVALID);
        }
        let grant = Grant {
            access_token: client_secret.to_owned(),
            refresh_token: None,
            token_type: "client_secret".into(),
            expires_at: None,
            scopes: vec![],
            refresh_by: None,
        };
        let secret = self
            .cipher
            .seal(
                session.customer_id,
                tenant_client_context(app.id.as_str(), tenant, client_id),
                &grant,
            )
            .await?;
        self.repository
            .save_tenant_client_setup(
                token,
                &TenantClientRecord {
                    client_id: client_id.to_owned(),
                    mcp_url,
                    secret,
                },
            )
            .await
    }

    /// The connect page's API key field, when this session has to show it:
    /// the app's API takes only keys, and the session holds none yet or the
    /// user is pasting one again (`asked`). None otherwise.
    pub async fn api_key_setup(
        &self,
        token: &str,
        asked: bool,
    ) -> Result<Option<ApiKeySetup>, Error> {
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        let Some(api_key) = &app.api_key else {
            return Ok(None);
        };
        if !asked && self.repository.api_key_setup(token).await?.is_some() {
            return Ok(None);
        }
        Ok(Some(ApiKeySetup {
            app_name: app.name.clone(),
            label: api_key.label.clone(),
            help: api_key.help.clone(),
            settings_url: api_key.settings_url.clone(),
            prefix: api_key.prefix.clone(),
        }))
    }

    /// Checks the API key the user pasted with the vendor, then holds it with
    /// this connect session: it becomes the connection's when the MCP consent
    /// goes through. `invalid_api_key` before any request, `api_key_refused`
    /// when the vendor refuses it, `api_key_unchecked` when the vendor can't
    /// say. No error carries the key.
    pub async fn save_api_key(&self, token: &str, input: &str) -> Result<(), Error> {
        const INVALID: Error = Error::InvalidRequest("invalid_api_key");
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        let api_key = app.api_key.as_ref().ok_or(INVALID)?;
        let key = input.trim();
        if !(1..=MAX_API_KEY_BYTES).contains(&key.len())
            || !key.bytes().all(|byte| byte.is_ascii_graphic())
            || api_key
                .prefix
                .as_deref()
                .is_some_and(|prefix| !key.starts_with(prefix))
        {
            return Err(INVALID);
        }
        match self.provider.check_api_key(&api_key.check_url, key).await {
            ApiKeyCheck::Accepted => {}
            ApiKeyCheck::Refused => return Err(Error::InvalidRequest("api_key_refused")),
            ApiKeyCheck::Failed => return Err(Error::InvalidRequest("api_key_unchecked")),
        }
        let grant = Grant {
            access_token: key.to_owned(),
            refresh_token: None,
            token_type: "api_key".into(),
            expires_at: None,
            scopes: vec![],
            refresh_by: None,
        };
        let envelope = self
            .cipher
            .seal(session.customer_id, api_key_context(token), &grant)
            .await?;
        self.repository.save_api_key_setup(token, &envelope).await
    }

    /// Stores the vendor account the user entered, for this connect and the
    /// connection it makes.
    pub async fn save_tenant(&self, token: &str, input: &str) -> Result<(), Error> {
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        let tenant = app
            .normalize_tenant(input)
            .ok_or(Error::InvalidRequest("invalid_tenant"))?;
        self.repository.save_session_tenant(token, &tenant).await
    }

    /// Stores the user's app. Both fields blank keeps the stored one.
    pub async fn save_customer_app(
        &self,
        token: &str,
        client_id: &str,
        client_secret: &str,
    ) -> Result<(), Error> {
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        if !app.customer_app {
            return Err(Error::InvalidRequest("invalid_customer_app"));
        }
        if client_id.is_empty() && client_secret.is_empty() {
            return self
                .repository
                .customer_app(session.customer_id, &session.user_id, app.id.as_str())
                .await?
                .map(|_| ())
                .ok_or(Error::InvalidRequest("invalid_customer_app"));
        }
        if !valid_slack_client(client_id, client_secret) {
            return Err(Error::InvalidRequest("invalid_customer_app"));
        }
        let grant = Grant {
            access_token: client_secret.to_owned(),
            refresh_token: None,
            token_type: "client_secret".into(),
            expires_at: None,
            scopes: vec![],
            refresh_by: None,
        };
        let secret = self
            .cipher
            .seal(
                Uuid::nil(),
                client_context(app.id.as_str(), client_id),
                &grant,
            )
            .await?;
        self.repository
            .save_customer_app(
                session.customer_id,
                &session.user_id,
                app.id.as_str(),
                &CustomerAppRecord {
                    client_id: client_id.to_owned(),
                    secret,
                },
            )
            .await
    }

    /// Starts the vendor's regular OAuth app flow; its callback saves the
    /// grant under `row_app_id`.
    #[allow(clippy::too_many_arguments)]
    async fn api_authorize(
        &self,
        app: &App,
        api: &ApiOAuth,
        customer_id: Uuid,
        user_id: String,
        row_app_id: String,
        redirect_url: String,
        traceparent: Option<String>,
        session_token: Option<String>,
    ) -> Result<String, Error> {
        self.require_customer_client(customer_id, app).await?;
        let client = if let Some(record) = self
            .repository
            .customer_client(customer_id, app.id.as_str(), None)
            .await?
        {
            self.open_customer_client(customer_id, app.id.as_str(), &record)
                .await?
        } else {
            self.own_apps
                .get(app.id.as_str())
                .cloned()
                .ok_or(Error::OAuth)?
        };
        let mut state_bytes = Zeroizing::new([0_u8; 32]);
        rand::rng().fill_bytes(&mut *state_bytes);
        let state = URL_SAFE_NO_PAD.encode(*state_bytes);
        let mut url = Url::parse(&api.authorization_url).map_err(|_| Error::OAuth)?;
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &client.id)
            .append_pair("redirect_uri", &self.callback_url(app.id.as_str()))
            .append_pair("state", &state);
        // The app's scopes win their parameter: never two of one name.
        let scopes_sent = !api.scopes.is_empty();
        url.query_pairs_mut().extend_pairs(
            api.authorize_params
                .iter()
                .filter(|(name, _)| !(scopes_sent && **name == api.scope_param)),
        );
        if scopes_sent {
            url.query_pairs_mut()
                .append_pair(&api.scope_param, &api.scopes.join(&api.scope_separator));
        }
        // These flows use the client secret, not PKCE: the sealed verifier is empty.
        let verifier = Grant {
            access_token: String::new(),
            refresh_token: None,
            token_type: "pkce".into(),
            expires_at: None,
            scopes: vec![],
            refresh_by: None,
        };
        let oauth_state = OAuthState {
            verifier: self
                .cipher
                .seal(customer_id, state_context(&state), &verifier)
                .await?,
            state,
            customer_id,
            user_id,
            app_id: row_app_id,
            redirect_url,
            client_id: client.id.clone(),
            issuer: API_ISSUER.to_owned(),
            kind: client.kind,
            expires_at: Utc::now() + SESSION_LIFETIME,
            traceparent,
            tenant: None,
            session_token,
            created_at: Utc::now(),
        };
        self.save_state(&oauth_state).await?;
        Ok(url.into())
    }

    /// The DCR client for this issuer, callback, and the app's scopes,
    /// registering one if none is stored or the stored one is `stale`. True
    /// when it came from storage.
    async fn dcr_client(
        &self,
        app: &App,
        server_url: &str,
        issuer: &str,
        redirect_uri: &str,
        stale: Option<&str>,
    ) -> Result<(Client, bool), Error> {
        let mut locked = self
            .repository
            .lock_client(issuer, redirect_uri, &app.scopes.join(" "))
            .await?;
        let stored = locked
            .get()
            .await?
            .filter(|record| stale != Some(record.id.as_str()));
        if let Some(record) = stored {
            let secret = match record.secret {
                Some(envelope) => {
                    let mut secret = self
                        .cipher
                        .open(Uuid::nil(), client_context(issuer, redirect_uri), &envelope)
                        .await?;
                    Some(Zeroizing::new(std::mem::take(&mut secret.access_token)))
                }
                None => None,
            };
            locked.commit().await?;
            let client = Client {
                id: record.id,
                secret,
                kind: ClientRegistration::Dcr,
            };
            return Ok((client, true));
        }
        let client = self
            .provider
            .register(server_url, redirect_uri, &app.scopes)
            .await?;
        let secret = if let Some(value) = &client.secret {
            let grant = Grant {
                access_token: value.to_string(),
                refresh_token: None,
                token_type: "client_secret".into(),
                expires_at: None,
                scopes: vec![],
                refresh_by: None,
            };
            Some(
                self.cipher
                    .seal(Uuid::nil(), client_context(issuer, redirect_uri), &grant)
                    .await?,
            )
        } else {
            None
        };
        locked
            .upsert(OAuthClientRecord {
                id: client.id.clone(),
                secret,
            })
            .await?;
        locked.commit().await?;
        Ok((client, false))
    }

    /// Where to send a user whose connect failed before the vendor's page:
    /// back to the customer with `status=error` and a reason, so their UI
    /// stops waiting. `InvalidState` when the session is gone or expired.
    pub async fn connect_failed(&self, token: &str, reason: &str) -> Result<String, Error> {
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        self.funnel(FunnelEvent {
            attempt: &attempt_id(&session.token),
            customer_id: session.customer_id,
            user_id: &session.user_id,
            app_id: &session.app_id,
            step: FunnelStep::Failed,
            detail: Some(reason),
            workspace_id: None,
            connection_id: None,
        })
        .await;
        return_url(&session.redirect_url, &session.app_id, Some(reason))
    }

    /// Saves the state a user is about to take to the vendor's authorize
    /// page, which is the funnel's `sent_to_vendor`.
    async fn save_state(&self, state: &OAuthState) -> Result<(), Error> {
        self.repository.save_state(state).await?;
        self.funnel_state(state, FunnelStep::SentToVendor, None, None, None)
            .await;
        Ok(())
    }

    /// Records a funnel step. A failed write is logged: counting never fails
    /// or stops a connect or a tool call.
    async fn funnel(&self, event: FunnelEvent<'_>) {
        if let Err(error) = self.repository.record_funnel(&event).await {
            tracing::warn!(error = ?error, step = event.step.as_str(), "couldn't record a funnel step");
        }
    }

    /// A funnel step of the attempt `state` came from. A state with no
    /// connect session (the API consent that follows an MCP one) counts as
    /// part of the attempt before it, so records nothing.
    async fn funnel_state(
        &self,
        state: &OAuthState,
        step: FunnelStep,
        detail: Option<&str>,
        workspace_id: Option<&str>,
        connection_id: Option<Uuid>,
    ) {
        let Some(token) = &state.session_token else {
            return;
        };
        self.funnel(FunnelEvent {
            attempt: &attempt_id(token),
            customer_id: state.customer_id,
            user_id: &state.user_id,
            app_id: &state.app_id,
            step,
            detail,
            workspace_id,
            connection_id,
        })
        .await;
    }

    /// Counts an agent's tool call toward the funnel: the first one after an
    /// install is its attempt's `first_tool_call`. Never fails.
    pub async fn record_tool_call(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        tool: &str,
        ok: bool,
    ) {
        // A vendor MCP client names any tool it likes: keep it short and printable.
        let tool: String = tool.chars().filter(|c| !c.is_control()).take(100).collect();
        let detail = if ok { tool } else { format!("{tool} failed") };
        if let Err(error) = self
            .repository
            .record_first_tool_call(customer_id, user_id, app_id, &detail)
            .await
        {
            tracing::warn!(error = ?error, "couldn't record a tool call in the funnel");
        }
    }

    /// The connect funnel of `app_id` for attempts that started in
    /// `[from, to)`, one customer's when given.
    pub async fn funnel_report(
        &self,
        app_id: &str,
        customer_id: Option<Uuid>,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<FunnelReport, Error> {
        let rows = self
            .repository
            .funnel_rows(app_id, customer_id, from, to)
            .await?;
        Ok(super::funnel::report(app_id, from, to, rows))
    }

    #[tracing::instrument(
        name = "connect.callback",
        skip_all,
        fields(app_id, registration_kind, outcome),
        err
    )]
    pub async fn callback(
        &self,
        state: &str,
        code: Option<&str>,
        vendor_error: Option<&str>,
        issuer: Option<&str>,
    ) -> Result<(String, Option<String>), Error> {
        let result = self.callback_inner(state, code, vendor_error, issuer).await;
        // Recorded once, here: tracing's log output appends every record of
        // a field, so a placeholder outcome would print beside the real one.
        tracing::Span::current().record(
            "outcome",
            match &result {
                Ok(CallbackEnd { outcome, .. }) => outcome,
                Err(_) => "error",
            },
        );
        result.map(|end| (end.redirect, end.traceparent))
    }

    async fn callback_inner(
        &self,
        state: &str,
        code: Option<&str>,
        vendor_error: Option<&str>,
        issuer: Option<&str>,
    ) -> Result<CallbackEnd, Error> {
        if state.contains('\0') {
            return Err(Error::InvalidState);
        }
        let taken = self
            .repository
            .take_state(state)
            .await?
            .ok_or(Error::InvalidState)?;
        let (state, failure) = match taken {
            TakenState::Valid(state) => (state, None),
            TakenState::Expired(state) => (state, Some("expired_state")),
            TakenState::Reused(state) => {
                if self.repository.connection_active_since(&state).await? {
                    return Ok(CallbackEnd {
                        redirect: return_url(&state.redirect_url, &state.app_id, None)?,
                        traceparent: state.traceparent,
                        outcome: "connected",
                    });
                }
                (state, Some("reused_state"))
            }
        };
        if let Some(traceparent) = &state.traceparent {
            connect_parent_span(traceparent);
            link_authorize_span(traceparent);
        }
        tracing::Span::current().record("app_id", state.app_id.as_str());
        tracing::Span::current().record("registration_kind", registration_name(state.kind));
        let returned = failure
            .or(vendor_error)
            .or(code.is_none().then_some("missing_code"));
        self.funnel_state(&state, FunnelStep::Returned, returned, None, None)
            .await;
        let outcome: Result<(), String> = if let Some(reason) = failure.or(vendor_error) {
            Err(reason.to_owned())
        } else if let Some(code) = code {
            let finished = if issuer.is_some_and(|issuer| !same_issuer(issuer, &state.issuer)) {
                tracing::warn!("OAuth callback from another issuer");
                Err(Error::OAuth)
            } else {
                self.finish_callback(&state, code).await
            };
            match finished {
                Ok(Some(next)) => {
                    return Ok(CallbackEnd {
                        redirect: next,
                        traceparent: state.traceparent,
                        outcome: "redirected",
                    });
                }
                Ok(None) => Ok(()),
                Err(error) => {
                    tracing::warn!(error = ?error, "OAuth callback failed");
                    Err("exchange_failed".to_owned())
                }
            }
        } else {
            Err("missing_code".to_owned())
        };
        if let Err(reason) = &outcome {
            self.funnel_state(&state, FunnelStep::Failed, Some(reason), None, None)
                .await;
        }
        let redirect = return_url(
            &state.redirect_url,
            &state.app_id,
            outcome.as_ref().err().map(String::as_str),
        )?;
        Ok(CallbackEnd {
            redirect,
            traceparent: state.traceparent,
            outcome: if outcome.is_ok() {
                "connected"
            } else {
                "error"
            },
        })
    }

    /// Saves the grant. Some(url) when the app's API consent comes next.
    async fn finish_callback(
        &self,
        state: &OAuthState,
        code: &str,
    ) -> Result<Option<String>, Error> {
        let app = self.app(base_app_id(&state.app_id))?;
        let own = match &state.tenant {
            Some(tenant) if state.kind == ClientRegistration::CustomerApp => self
                .attempt_tenant_client(
                    app,
                    state.customer_id,
                    tenant,
                    state.session_token.as_deref(),
                    Some(&state.client_id),
                )
                .await?
                .map(|record| (tenant, record)),
            _ => None,
        };
        let client = match &own {
            Some((tenant, record)) => {
                self.open_tenant_client(state.customer_id, app.id.as_str(), tenant, record)
                    .await?
            }
            None => self.client_for_state(state).await?,
        };
        let verifier = self
            .cipher
            .open(
                state.customer_id,
                state_context(&state.state),
                &state.verifier,
            )
            .await?;
        let api_leg = state.issuer == API_ISSUER;
        let exchanged = if api_leg {
            let api = app.api.as_ref().ok_or(Error::OAuth)?;
            self.provider
                .api_exchange(api, &self.callback_url(app.id.as_str()), &client, code)
                .await?
        } else {
            let server_url = if let Some((_, record)) = &own {
                record.mcp_url.clone()
            } else if let Some(tenant) = &state.tenant {
                app.mcp_url_for(Some(tenant))
            } else {
                self.server_url(app, state.customer_id, &state.user_id, None)
                    .await?
            };
            self.provider
                .exchange(
                    &server_url,
                    &self.redirect_uri(app, state.customer_id, state.kind),
                    &client,
                    &verifier.access_token,
                    code,
                    &app.scopes,
                )
                .await?
        };
        let ApiExchange {
            mut grant,
            slack_install,
            mut account,
            workspace,
        } = exchanged;
        if !api_leg {
            known_refresh_lifetime(app, None, &mut grant);
        }
        // workers-oauth-provider's tokens name the vendor user, who is what a
        // new consent's revocation goes by. Never logged.
        if !api_leg && app.client_per_customer() && account.is_none() {
            account = token_user(&grant.access_token).map(str::to_owned);
        }
        let replaces = !api_leg && app.consent_ends_older_grants() && account.is_some();
        let mut pending = self.repository.lock_connection(state).await?;
        let envelope = self
            .cipher
            .seal(state.customer_id, pending.id(), &grant)
            .await?;
        pending.save(state, &grant, &envelope).await?;
        let bot = match slack_install {
            Some(install) => Some(
                self.seal_slack_bot(state.customer_id, pending.id(), install)
                    .await?,
            ),
            None => None,
        };
        pending.save_slack_bot(bot.as_ref()).await?;
        pending
            .save_vendor_account(account.as_deref().map(account_digest).as_deref())
            .await?;
        // The key pasted before this consent becomes the user's, beside the
        // MCP grant, now that the consent proved who they are at the vendor.
        if app.api_key.is_some()
            && !api_leg
            && let Some(token) = &state.session_token
            && let Some(sealed) = pending.take_api_key(token).await?
        {
            let key = self
                .cipher
                .open(state.customer_id, api_key_context(token), &sealed)
                .await?;
            let key_connection_id = Uuid::now_v7();
            let envelope = self
                .cipher
                .seal(state.customer_id, key_connection_id, &key)
                .await?;
            pending
                .save_api_key(
                    state,
                    &format!("{}{API_ROW_SUFFIX}", app.id),
                    key_connection_id,
                    &envelope,
                )
                .await?;
        }
        let connection_id = pending.id();
        pending.commit().await?;
        self.funnel_state(
            state,
            FunnelStep::Installed,
            None,
            workspace.as_deref(),
            Some(connection_id),
        )
        .await;
        if replaces {
            // The vendor has just ended the grants this vendor user gave the
            // customer's client before. Only another of the customer's users
            // can hold one: every customer has its own client.
            match self
                .repository
                .replace_account_connections(connection_id, REAUTH_REPLACED_BY_NEW_CONSENT)
                .await
            {
                Ok(0) => {}
                Ok(replaced) => {
                    tracing::info!(replaced, "new consent replaced older connections")
                }
                Err(error) => {
                    tracing::warn!(error = ?error, "marking replaced connections failed")
                }
            }
        }
        if bot.is_some()
            && let Some(home) = &self.slack_home
        {
            home.connected(state.customer_id, state.user_id.clone());
        }
        match app.api.as_ref().filter(|_| !api_leg) {
            Some(api) => self
                .api_authorize(
                    app,
                    api,
                    state.customer_id,
                    state.user_id.clone(),
                    format!("{}{API_ROW_SUFFIX}", app.id),
                    state.redirect_url.clone(),
                    state.traceparent.clone(),
                    None,
                )
                .await
                .map(Some),
            None => Ok(None),
        }
    }

    async fn seal_slack_bot(
        &self,
        customer_id: Uuid,
        connection_id: Uuid,
        install: SlackInstall,
    ) -> Result<SealedSlackBot, Error> {
        // The cipher seals grants; the bot token rides in one's access token.
        let carrier = Grant {
            access_token: install.token.to_string(),
            refresh_token: None,
            token_type: "bot".into(),
            expires_at: None,
            scopes: vec![],
            refresh_by: None,
        };
        let envelope = self
            .cipher
            .seal(customer_id, slack_bot_context(connection_id), &carrier)
            .await?;
        Ok(SealedSlackBot {
            connection_id,
            team_id: install.team_id,
            slack_user_id: install.slack_user_id,
            envelope,
        })
    }

    async fn client_for_state(&self, state: &OAuthState) -> Result<Client, Error> {
        self.client_for(
            state.customer_id,
            state.kind,
            &state.issuer,
            &state.app_id,
            &state.client_id,
            None,
        )
        .await
    }

    /// The client and its secret. `locked` is a grant lock already held, as
    /// in `server_url`.
    async fn client_for(
        &self,
        customer_id: Uuid,
        kind: ClientRegistration,
        issuer: &str,
        app_id: &str,
        client_id: &str,
        mut locked: Option<&mut dyn LockedGrant>,
    ) -> Result<Client, Error> {
        let secret = match kind {
            ClientRegistration::OwnApp => {
                let app_id = base_app_id(app_id);
                let retired = self
                    .retired_own_apps
                    .get(app_id)
                    .map_or(&[][..], Vec::as_slice);
                return own_app_client(self.own_apps.get(app_id), retired, client_id)
                    .cloned()
                    .ok_or(Error::NeedsReauth);
            }
            ClientRegistration::Dcr => {
                // A replaced registration keeps its row, so its grants still
                // refresh with their own secret. No row: a public client.
                let found = match locked {
                    Some(locked) => locked.client(issuer, client_id).await?,
                    None => self.repository.get_client(issuer, client_id).await?,
                };
                match found {
                    Some((
                        redirect_uri,
                        OAuthClientRecord {
                            secret: Some(envelope),
                            ..
                        },
                    )) => {
                        let mut secret = self
                            .cipher
                            .open(
                                Uuid::nil(),
                                client_context(issuer, &redirect_uri),
                                &envelope,
                            )
                            .await?;
                        Some(Zeroizing::new(std::mem::take(&mut secret.access_token)))
                    }
                    _ => None,
                }
            }
            ClientRegistration::CustomerApp => {
                let customer = match locked.as_deref_mut() {
                    Some(locked) => {
                        locked
                            .customer_client(customer_id, base_app_id(app_id), client_id)
                            .await?
                    }
                    None => {
                        self.repository
                            .customer_client(customer_id, base_app_id(app_id), Some(client_id))
                            .await?
                    }
                };
                if let Some(record) = customer {
                    return self
                        .open_customer_client(customer_id, base_app_id(app_id), &record)
                        .await;
                }
                let envelope = match locked {
                    Some(locked) => {
                        locked
                            .customer_app_secret(base_app_id(app_id), client_id)
                            .await?
                    }
                    None => {
                        self.repository
                            .customer_app_secret(base_app_id(app_id), client_id)
                            .await?
                    }
                }
                .ok_or(Error::NeedsReauth)?;
                let mut secret = self
                    .cipher
                    .open(
                        Uuid::nil(),
                        client_context(base_app_id(app_id), client_id),
                        &envelope,
                    )
                    .await?;
                Some(Zeroizing::new(std::mem::take(&mut secret.access_token)))
            }
            _ => None,
        };
        Ok(Client {
            id: client_id.to_owned(),
            secret,
            kind,
        })
    }

    /// The grant the vendor's MCP server takes.
    pub async fn mcp_grant(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Grant, Error> {
        self.load_grant(customer_id, user_id, app_id, None).await
    }

    /// The grant for calling the vendor directly: the API one, for an app that has one.
    #[tracing::instrument(name = "connect.connections.export", skip_all, fields(customer_id = %customer_id, app_id = %super::log_app_id(app_id), outcome), err)]
    pub async fn export(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Grant, Error> {
        let app = self.app(app_id)?;
        if app.api.is_none() && app.api_key.is_none() {
            return self.load_grant(customer_id, user_id, app_id, None).await;
        }
        // Grants from before the app had API access, or without every scope
        // it asks for now (an older grant, a box unticked at consent), don't
        // do the job: send those users through connect again, instead of a
        // vendor 401 or an obscure 403.
        if let Some(api) = app.api.as_ref().filter(|api| api.serves_mcp) {
            let locked = self
                .repository
                .lock_grant(customer_id, user_id, app_id)
                .await?
                .ok_or(Error::NotFound)?;
            let record = locked.record();
            let current = api_grant_is_current(api, record.issuer.as_deref(), &record.scopes);
            locked.commit().await?;
            if !current {
                self.mark_needs_reauth(customer_id, user_id, app_id).await?;
                return Err(Error::NeedsReauth);
            }
            return self.load_grant(customer_id, user_id, app_id, None).await;
        }
        // The API's grant, or the user's key for an `[api_key]` app: that one
        // has no expiry, so it's returned as stored and never refreshed.
        let row = format!("{app_id}{API_ROW_SUFFIX}");
        match self.load_grant(customer_id, user_id, &row, None).await {
            // The API leg needs a new consent; the MCP grant beside it stays
            // usable, and without one there's nothing to reconnect.
            Err(Error::NotFound | Error::NeedsReauth) => {
                let connected = self
                    .repository
                    .lock_grant(customer_id, user_id, app_id)
                    .await?
                    .ok_or(Error::NotFound)?;
                connected.commit().await?;
                Err(Error::NeedsReauth)
            }
            result => result,
        }
    }

    /// Deletes a user's connection, then revokes at the vendor unless another
    /// of the user's live connections needs the same grant. The delete commits
    /// first: a vendor that fails or hangs can't keep a connection alive.
    #[tracing::instrument(name = "connect.connections.delete", skip_all, fields(customer_id = %customer_id, app_id = %super::log_app_id(app_id), external_user_hash = %super::hash_user(user_id), outcome), err)]
    pub async fn disconnect(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<Disconnected>, Error> {
        // The bot's row goes with the connection's, and the bot is never used
        // once it's gone, so the Home is told first. A bot that can't be read
        // only costs the user's App Home its update.
        let bot = match &self.slack_home {
            Some(_) if app_id == SLACK_APP_ID => self
                .slack_bot(customer_id, user_id)
                .await
                .unwrap_or_else(|error| {
                    tracing::warn!(error = ?error, "Slack bot unreadable at disconnect");
                    None
                }),
            _ => None,
        };
        if let (Some(home), Some(bot)) = (&self.slack_home, &bot)
            && tokio::time::timeout(SLACK_HOME_BUDGET, home.disconnecting(customer_id, bot))
                .await
                .is_err()
        {
            tracing::warn!("Slack Home publish at disconnect timed out");
        }
        drop(bot);
        let app = self
            .apps
            .iter()
            .find(|app| app.id.as_str() == base_app_id(app_id));
        let group = app.map(|app| self.grant_group(app)).unwrap_or_default();
        let Some(deleted) = self
            .repository
            .delete_connection(customer_id, user_id, app_id, &group)
            .await?
        else {
            tracing::Span::current().record("outcome", "not_found");
            return Ok(None);
        };
        let mut vendor_grant_revoked = false;
        for grant in &deleted {
            // A key the user made at the vendor: no OAuth server issued it,
            // and sending it to one's revocation endpoint would only leak it.
            // The user deletes it at the vendor.
            if grant.issuer.as_deref() == Some(API_KEY_ISSUER) {
                continue;
            }
            // A second grant from the app's `[api]` flow is the API's own
            // OAuth server's, which may revoke elsewhere.
            let api_grant = grant.issuer.as_deref() == Some(API_ISSUER);
            let whole_grant =
                app.and_then(|app| app.revokes_for(api_grant)) == Some(Revokes::Grant);
            let kept_for = if grant.client_shared {
                Some("the same user's other app on this client")
            } else if whole_grant && grant.account_shared {
                Some("another live connection of the same vendor user")
            } else if whole_grant && self.whole_grants_shared_with.is_some() {
                Some("the other deployment, which shares this vendor app")
            } else {
                None
            };
            if let Some(kept_for) = kept_for {
                tracing::info!(
                    connection_id = %grant.connection_id,
                    app_id,
                    kept_for,
                    shared_with = self.whole_grants_shared_with.as_deref(),
                    "vendor grant left in place at disconnect"
                );
                continue;
            }
            let Some((app, (style, revocation_url))) =
                app.and_then(|app| Some((app, app.revocation_for(api_grant)?)))
            else {
                continue;
            };
            match self
                .revoke(customer_id, app, style, revocation_url, grant)
                .await
            {
                Ok(()) => vendor_grant_revoked = true,
                Err(error) => tracing::warn!(
                    connection_id = %grant.connection_id,
                    error = %error,
                    "vendor grant revocation failed"
                ),
            }
        }
        tracing::Span::current().record(
            "outcome",
            if vendor_grant_revoked {
                "revoked"
            } else {
                "deleted"
            },
        );
        Ok(Some(Disconnected {
            vendor_grant_revoked,
        }))
    }

    /// The apps whose grants a revoke of `app`'s may kill: every app revoking
    /// at one of the endpoints where `app`'s grants revoke the vendor user's
    /// whole grant. Google's revoke takes the whole project, so all of
    /// Google's apps are one group; empty when `app` only revokes tokens.
    fn grant_group(&self, app: &App) -> Vec<String> {
        let endpoints = |app: &App| -> Vec<(String, Revokes)> {
            [false, true]
                .into_iter()
                .filter_map(|api_grant| {
                    let (_, url) = app.revocation_for(api_grant)?;
                    Some((url.to_owned(), app.revokes_for(api_grant)?))
                })
                .collect()
        };
        let whole: Vec<String> = endpoints(app)
            .into_iter()
            .filter(|(_, revokes)| *revokes == Revokes::Grant)
            .map(|(url, _)| url)
            .collect();
        if whole.is_empty() {
            return Vec::new();
        }
        self.apps
            .iter()
            .filter(|other| endpoints(other).iter().any(|(url, _)| whole.contains(url)))
            .map(|other| other.id.as_str().to_owned())
            .collect()
    }

    async fn revoke(
        &self,
        customer_id: Uuid,
        app: &App,
        style: Revocation,
        revocation_url: &str,
        deleted: &DeletedGrant,
    ) -> Result<(), RevokeError> {
        let grant = self
            .cipher
            .open(customer_id, deleted.connection_id, &deleted.envelope)
            .await
            .map_err(|_| RevokeError::Cipher)?;
        let client = match style {
            Revocation::Rfc7009 | Revocation::Github | Revocation::JsonBasic => {
                self.revoke_client(customer_id, app, deleted).await
            }
            _ => None,
        };
        self.provider
            .revoke(style, revocation_url, &grant, client.as_ref())
            .await
    }

    /// The deleted grant's OAuth client, as a refresh finds it. A secret that
    /// can't be found any more leaves the client's id, enough for a public
    /// client's revocation.
    async fn revoke_client(
        &self,
        customer_id: Uuid,
        app: &App,
        deleted: &DeletedGrant,
    ) -> Option<Client> {
        let client_id = deleted.client_id.as_deref()?;
        let kind = deleted.kind?;
        let found = match deleted.issuer.as_deref() {
            Some(issuer) => {
                self.client_for(customer_id, kind, issuer, app.id.as_str(), client_id, None)
                    .await
            }
            None => Err(Error::NeedsReauth),
        };
        Some(found.unwrap_or_else(|error| {
            tracing::debug!(error = ?error, "revoking without the client's secret");
            Client {
                id: client_id.to_owned(),
                secret: None,
                kind,
            }
        }))
    }

    /// Where the gateway forwards this user's MCP requests.
    pub async fn mcp_url(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<String, Error> {
        let app = self
            .apps
            .iter()
            .find(|app| app.id.as_str() == app_id && app.status == Status::Live)
            .ok_or(Error::NotFound)?;
        match self.server_url(app, customer_id, user_id, None).await {
            Err(Error::InvalidRequest(_)) => Err(Error::NotFound),
            result => result,
        }
    }

    pub async fn recover_vendor_unauthorized(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        rejected_access_token: &str,
        can_retry: bool,
        already_retried: bool,
    ) -> Result<Option<Grant>, Error> {
        if already_retried {
            // The vendor refused a token it just issued. With a refresh token
            // the grant is alive (the refresh worked), so this is the vendor's
            // failure, not the user's; without one, reconnecting is the only
            // way back.
            let mut locked = self
                .repository
                .lock_grant(customer_id, user_id, app_id)
                .await?
                .ok_or(Error::NotFound)?;
            let grant = self
                .cipher
                .open(
                    customer_id,
                    locked.record().stored.connection_id,
                    &locked.record().stored.envelope,
                )
                .await?;
            if grant.refresh_token.is_some() {
                locked.commit().await?;
                return Err(Error::OAuth);
            }
            locked.needs_reauth(Some(REAUTH_VENDOR_REJECTED)).await?;
            locked.commit().await?;
            return Err(Error::NeedsReauth);
        }
        if can_retry {
            return self
                .load_grant(customer_id, user_id, app_id, Some(rejected_access_token))
                .await
                .map(Some);
        }
        Ok(None)
    }

    async fn mark_needs_reauth(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<(), Error> {
        let mut locked = self
            .repository
            .lock_grant(customer_id, user_id, app_id)
            .await?
            .ok_or(Error::NotFound)?;
        locked.needs_reauth(None).await?;
        locked.commit().await
    }

    /// Refreshes the grants nobody used while their refresh token ran down:
    /// those past their `refresh_by`, and those whose last refresh the vendor
    /// failed ([`UNSETTLED_RETRY`]). Each goes through the same lock and
    /// check as an export, so two sweeps, or a sweep and an export, refresh a
    /// grant once. How many it checked; failures are logged by
    /// `connect.token.keep_alive`, and a transient one is tried again by a
    /// sweep a minute on.
    pub async fn refresh_idle_grants(&self) -> Result<usize, Error> {
        let due = self
            .repository
            .grants_due_refresh(Utc::now(), IDLE_REFRESH_BATCH)
            .await?;
        for grant in &due {
            // Logged by its span.
            let _ = self
                .keep_alive(grant.customer_id, &grant.user_id, &grant.app_id)
                .await;
        }
        Ok(due.len())
    }

    #[tracing::instrument(name = "connect.token.keep_alive", skip_all, fields(app_id = %super::log_app_id(app_id), outcome), err)]
    async fn keep_alive(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<(), Error> {
        self.load_grant_for(customer_id, user_id, app_id, None, RefreshFor::Sweep)
            .await
            .map(drop)
    }

    async fn load_grant(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        rejected_access_token: Option<&str>,
    ) -> Result<Grant, Error> {
        self.load_grant_for(
            customer_id,
            user_id,
            app_id,
            rejected_access_token,
            RefreshFor::Request,
        )
        .await
    }

    async fn load_grant_for(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        rejected_access_token: Option<&str>,
        refresh_for: RefreshFor,
    ) -> Result<Grant, Error> {
        let service = self.clone();
        let user_id = user_id.to_owned();
        let app_id = app_id.to_owned();
        let rejected_access_token = rejected_access_token.map(str::to_owned);
        // Its own task: if the caller hangs up mid-refresh, a vendor that
        // already rotated the refresh token still gets its new one saved.
        tokio::spawn(async move {
            service
                .load_grant_locked(
                    customer_id,
                    &user_id,
                    &app_id,
                    rejected_access_token.as_deref(),
                    refresh_for,
                )
                .await
        })
        .await
        .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
    }

    async fn load_grant_locked(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        rejected_access_token: Option<&str>,
        refresh_for: RefreshFor,
    ) -> Result<Grant, Error> {
        let mut locked = self
            .repository
            .lock_grant(customer_id, user_id, app_id)
            .await?
            .ok_or(Error::NotFound)?;
        let record = locked.record();
        if record.needs_reauth {
            return Err(Error::NeedsReauth);
        }
        let mut grant = self
            .cipher
            .open(
                customer_id,
                record.stored.connection_id,
                &record.stored.envelope,
            )
            .await?;
        if rejected_access_token.is_some_and(|token| token == grant.access_token)
            || grant
                .expires_at
                .is_some_and(|expiry| expiry <= Utc::now() + REFRESH_WINDOW)
            || grant.refresh_by.is_some_and(|by| by <= Utc::now())
        {
            grant = match self
                .refresh_grant(
                    &mut *locked,
                    customer_id,
                    user_id,
                    app_id,
                    &grant,
                    refresh_for,
                )
                .await
            {
                Ok(refreshed) => refreshed,
                Err(RefreshError::InvalidGrant) => {
                    locked.needs_reauth(Some(REAUTH_VENDOR_REJECTED)).await?;
                    locked.commit().await?;
                    return Err(Error::NeedsReauth);
                }
                // The vendor failed, so the grant is unsettled: a refresh
                // it never answered may have rotated the refresh token, and
                // only a new try inside the vendor's reuse interval gets the
                // rotated one. The sweep makes that try, used or not.
                Err(RefreshError::Unavailable { retry_after }) => {
                    let wait = retry_after
                        .and_then(|wait| Duration::from_std(wait).ok())
                        .map_or(UNSETTLED_RETRY, |wait| wait.max(UNSETTLED_RETRY));
                    locked.retry_by(Utc::now() + wait).await?;
                    locked.commit().await?;
                    return Err(Error::OAuth);
                }
                Err(RefreshError::Other(error)) => return Err(error),
            };
            tracing::Span::current().record("outcome", "refreshed");
        } else {
            tracing::Span::current().record("outcome", "cached");
        }
        locked.commit().await?;
        Ok(grant)
    }

    #[tracing::instrument(name = "connect.token.refresh", skip_all, fields(app_id = %app_id, registration_kind, attempts, outcome), err)]
    async fn refresh_grant(
        &self,
        locked: &mut dyn LockedGrant,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        grant: &Grant,
        refresh_for: RefreshFor,
    ) -> Result<Grant, RefreshError> {
        let result = self
            .refresh_grant_inner(locked, customer_id, user_id, app_id, grant, refresh_for)
            .await;
        // Recorded once, here: tracing's log output appends every record of
        // a field, so a placeholder outcome would print beside the real one.
        tracing::Span::current().record(
            "outcome",
            match &result {
                Ok(_) => "refreshed",
                Err(RefreshError::InvalidGrant) => "invalid_grant",
                Err(RefreshError::Unavailable { .. }) => "unavailable",
                Err(RefreshError::Other(_)) => "error",
            },
        );
        // infra/stacks/macro-connect/alerts.ts counts these exact messages for refresh outcomes.
        // A vendor that failed rather than refused is its own line: the sweep
        // tries that grant again every minute, so counting each try as a
        // failure would let one vendor outage trip the failure alarm alone.
        match &result {
            Ok(grant) => tracing::info!(
                app_id = %app_id,
                refresh_by = ?grant.refresh_by,
                "grant refresh ok"
            ),
            Err(RefreshError::InvalidGrant) => {
                tracing::info!(app_id = %app_id, reason = "invalid_grant", "grant refresh failed")
            }
            Err(RefreshError::Other(_)) => {
                tracing::info!(app_id = %app_id, reason = "error", "grant refresh failed")
            }
            Err(RefreshError::Unavailable { .. }) => {
                tracing::info!(app_id = %app_id, "grant refresh unavailable")
            }
        }
        result
    }

    /// The vendor's refresh, tried again while its token endpoint fails
    /// rather than refuses, and not before the vendor said to (see
    /// [`retry_as_asked`]), for as long as whoever waits on it allows
    /// ([`RefreshFor`]). A refusal, a success, or any other error ends it at
    /// once. Runs under the grant's lock, so concurrent refreshes of one
    /// grant still wait for this one.
    async fn vendor_refresh(
        &self,
        app: &App,
        client: &Client,
        server_url: Option<&str>,
        grant: &Grant,
        refresh_for: RefreshFor,
    ) -> Result<Grant, RefreshError> {
        let callback_url = self.callback_url(app.id.as_str());
        let (patience, deadline) = match refresh_for {
            RefreshFor::Request => (
                &REFRESH_PATIENCE,
                Some(tokio::time::Instant::now() + REFRESH_DEADLINE),
            ),
            RefreshFor::Sweep => (&vendor::PATIENCE, None),
        };
        let (result, attempts) = retry_as_asked(
            patience,
            || async {
                let refresh = async {
                    match (server_url, app.api.as_ref()) {
                        (Some(server_url), _) => {
                            self.provider
                                .refresh(server_url, &callback_url, client, grant)
                                .await
                        }
                        (None, Some(api)) => self.provider.api_refresh(api, client, grant).await,
                        (None, None) => Err(RefreshError::Other(Error::OAuth)),
                    }
                };
                // A try still out at the deadline is a vendor that didn't
                // answer: unsettled, like its own timeout.
                match deadline {
                    Some(deadline) => tokio::time::timeout_at(deadline, refresh)
                        .await
                        .unwrap_or(Err(RefreshError::Unavailable { retry_after: None })),
                    None => refresh.await,
                }
            },
            |error| match error {
                RefreshError::Unavailable {
                    retry_after: Some(wait),
                } => Retry::After(*wait),
                RefreshError::Unavailable { retry_after: None } => Retry::Backoff,
                _ => Retry::Never,
            },
        )
        .await;
        tracing::Span::current().record("attempts", attempts);
        result
    }

    async fn refresh_grant_inner(
        &self,
        locked: &mut dyn LockedGrant,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        grant: &Grant,
        refresh_for: RefreshFor,
    ) -> Result<Grant, RefreshError> {
        let record = locked.record();
        let issuer = record.issuer.clone().ok_or(RefreshError::InvalidGrant)?;
        let client_id = record.client_id.clone().ok_or(RefreshError::InvalidGrant)?;
        let kind = record.kind.ok_or(RefreshError::InvalidGrant)?;
        tracing::Span::current().record("registration_kind", registration_name(kind));
        let app = self.app(base_app_id(app_id)).map_err(RefreshError::Other)?;
        let client = if kind == ClientRegistration::CustomerApp && byo(app).is_some() {
            // The account's own client. Gone means the grant can't refresh.
            let tenant = locked
                .tenant(customer_id, user_id, app.id.as_str())
                .await
                .map_err(RefreshError::Other)?
                .ok_or(RefreshError::InvalidGrant)?
                .tenant;
            let record = locked
                .tenant_client(customer_id, app.id.as_str(), &tenant, &client_id)
                .await
                .map_err(RefreshError::Other)?
                .ok_or(RefreshError::InvalidGrant)?;
            self.open_tenant_client(customer_id, app.id.as_str(), &tenant, &record)
                .await
                .map_err(RefreshError::Other)?
        } else {
            self.client_for(customer_id, kind, &issuer, app_id, &client_id, Some(locked))
                .await
                .map_err(|error| match error {
                    Error::NeedsReauth => RefreshError::InvalidGrant,
                    other => RefreshError::Other(other),
                })?
        };
        let server_url = if issuer == API_ISSUER {
            None
        } else {
            Some(
                self.server_url(app, customer_id, user_id, Some(locked))
                    .await
                    .map_err(RefreshError::Other)?,
            )
        };
        let mut refreshed = self
            .vendor_refresh(app, &client, server_url.as_deref(), grant, refresh_for)
            .await?;
        if server_url.is_some() {
            known_refresh_lifetime(app, grant.refresh_token.as_deref(), &mut refreshed);
        }
        let envelope = self
            .cipher
            .seal(
                customer_id,
                locked.record().stored.connection_id,
                &refreshed,
            )
            .await
            .map_err(RefreshError::Other)?;
        locked
            .save(&envelope, &refreshed.scopes)
            .await
            .map_err(RefreshError::Other)?;
        Ok(refreshed)
    }
}

/// Gives a grant from an app's MCP server the refresh-by time its app's
/// `refresh_token_expires_in` implies, when the vendor's answer named none
/// and issued a new refresh token (not `previous`, the one it replaces): a
/// refresh token kept from before doesn't roll.
fn known_refresh_lifetime(app: &App, previous: Option<&str>, grant: &mut Grant) {
    if grant.refresh_by.is_some() {
        return;
    }
    let (Some(seconds), Some(token)) = (app.refresh_token_expires_in, &grant.refresh_token) else {
        return;
    };
    if previous == Some(token.as_str()) {
        return;
    }
    grant.refresh_by = super::refresh_by(Utc::now(), Duration::seconds(i64::from(seconds)));
}

/// A customer's OAuth client partition: the first 16 bytes of
/// SHA-256(`connect-oauth-client:` + customer id), lowercase hex. It names
/// the customer's own CIMD document and DCR callback at an app with a
/// client per customer, without saying who the customer is.
pub(crate) fn client_partition(customer_id: Uuid) -> String {
    use sha2::{Digest as _, Sha256};
    Sha256::digest(format!("connect-oauth-client:{customer_id}").as_bytes())
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Whether `value` can be a [`client_partition`]: 32 lowercase hex digits.
pub fn is_client_partition(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// The vendor user in a workers-oauth-provider access token,
/// `userId:grantId:secret`; `None` for any other shape.
pub(crate) fn token_user(access_token: &str) -> Option<&str> {
    let mut parts = access_token.split(':');
    let (Some(user), Some(grant), Some(secret), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    (!user.is_empty() && !grant.is_empty() && !secret.is_empty()).then_some(user)
}

/// What Connect keeps of a vendor's user id: its SHA-256, hex. Only ever
/// compared, so the id itself never reaches the database.
pub(crate) fn account_digest(account: &str) -> String {
    use sha2::{Digest as _, Sha256};
    Sha256::digest(account.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The customer's redirect URL with the outcome: `status`, `app_id`, and on
/// failure a `reason`.
fn return_url(redirect_url: &str, app_id: &str, failure: Option<&str>) -> Result<String, Error> {
    let mut redirect = Url::parse(redirect_url).map_err(|_| Error::InvalidState)?;
    redirect
        .query_pairs_mut()
        .append_pair(
            "status",
            if failure.is_some() {
                "error"
            } else {
                "connected"
            },
        )
        .append_pair("app_id", base_app_id(app_id));
    if let Some(reason) = failure {
        redirect.query_pairs_mut().append_pair("reason", reason);
    }
    Ok(redirect.to_string())
}

pub async fn set_redirect_origins(
    repository: &dyn OAuthRepository,
    customer_id: Uuid,
    origins: &[String],
) -> Result<bool, Error> {
    if origins.is_empty() {
        return Err(Error::InvalidRequest("redirect_origin_required"));
    }
    for origin in origins {
        validate_origin(origin)?;
    }
    repository.set_redirect_origins(customer_id, origins).await
}

pub fn validate_origin(origin: &str) -> Result<(), Error> {
    let url = Url::parse(origin).map_err(|_| Error::InvalidRequest("invalid_redirect_origin"))?;
    let allowed_scheme = url.scheme() == "https"
        || (url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1")));
    if !allowed_scheme
        || url.origin().ascii_serialization() != origin
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(Error::InvalidRequest("invalid_redirect_origin"));
    }
    Ok(())
}

pub fn registration_name(kind: ClientRegistration) -> &'static str {
    match kind {
        ClientRegistration::Cimd => "cimd",
        ClientRegistration::Dcr => "dcr",
        ClientRegistration::OwnApp => "own_app",
        ClientRegistration::ApiKey => "api_key",
        ClientRegistration::CustomerApp => "customer_app",
    }
}

fn valid_slack_client(client_id: &str, client_secret: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    client_id
        .split_once('.')
        .is_some_and(|(team, app)| digits(team) && digits(app))
        && (16..=128).contains(&client_secret.len())
        && client_secret.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Slack's prefilled "create from a manifest" link for the user's own app.
fn slack_manifest_url(scopes: &[String], callback_url: &str) -> String {
    let manifest = serde_json::json!({
        "display_information": { "name": "Macro Connect" },
        "oauth_config": {
            "redirect_urls": [callback_url],
            "scopes": { "user": scopes },
        },
        "settings": {
            "org_deploy_enabled": false,
            "socket_mode_enabled": false,
            "token_rotation_enabled": false,
            "is_mcp_enabled": true,
        },
    });
    let mut url = Url::parse("https://api.slack.com/apps").expect("static URL");
    url.query_pairs_mut()
        .append_pair("new_app", "1")
        .append_pair("manifest_json", &manifest.to_string());
    url.into()
}

/// RFC 9207: a callback naming its issuer must name the flow's, or it is a
/// mix-up across vendors sharing the one callback. An API leg's issuer is
/// Connect's own label, with nothing to compare against.
fn same_issuer(callback: &str, flow: &str) -> bool {
    flow == API_ISSUER || callback.trim_end_matches('/') == flow.trim_end_matches('/')
}

fn state_context(state: &str) -> Uuid {
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(state.as_bytes());
    Uuid::from_slice(&digest[..16]).expect("SHA-256 supplies 16 bytes")
}

/// A Slack bot's envelope opens only as that connection's bot: never as its
/// grant (whose context is the bare connection id), nor the reverse.
fn slack_bot_context(connection_id: Uuid) -> Uuid {
    state_context(&format!("slack_bot\0{connection_id}"))
}

fn client_context(issuer: &str, redirect_uri: &str) -> Uuid {
    state_context(&format!("{issuer}\0{redirect_uri}"))
}

fn tenant_client_context(app_id: &str, tenant: &str, client_id: &str) -> Uuid {
    state_context(&format!("tenant_client\0{app_id}\0{tenant}\0{client_id}"))
}

/// A pasted API key opens only with the connect session it was pasted in,
/// until a consent moves it to its connection's own context.
fn api_key_context(session_token: &str) -> Uuid {
    state_context(&format!("api_key\0{session_token}"))
}

fn customer_client_context(app_id: &str, client_id: &str) -> Uuid {
    state_context(&format!("customer_client\0{app_id}\0{client_id}"))
}

/// Whether the app's accounts bring their own OAuth client and connection.
fn byo(app: &App) -> Option<Byo> {
    app.tenant.as_ref().and_then(|tenant| tenant.byo)
}

fn parse_traceparent(value: &str) -> Option<opentelemetry::trace::SpanContext> {
    use opentelemetry::trace::{SpanContext, SpanId, TraceFlags, TraceId, TraceState};
    let mut parts = value.split('-');
    let (Some("00"), Some(trace), Some(span), Some(flags), None) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return None;
    };
    let (Ok(trace_id), Ok(span_id), Ok(flags)) = (
        TraceId::from_hex(trace),
        SpanId::from_hex(span),
        u8::from_str_radix(flags, 16),
    ) else {
        return None;
    };
    let context = SpanContext::new(
        trace_id,
        span_id,
        TraceFlags::new(flags),
        true,
        TraceState::default(),
    );
    context.is_valid().then_some(context)
}

fn connect_parent_span(value: &str) {
    use opentelemetry::trace::TraceContextExt as _;
    use tracing_opentelemetry::OpenTelemetrySpanExt as _;
    if let Some(context) = parse_traceparent(value) {
        let parent = opentelemetry::Context::new().with_remote_span_context(context);
        let _ = tracing::Span::current().set_parent(parent);
    }
}

fn link_authorize_span(value: &str) {
    use tracing_opentelemetry::OpenTelemetrySpanExt as _;
    if let Some(context) = parse_traceparent(value) {
        tracing::Span::current().add_link(context);
    }
}

fn current_traceparent() -> Option<String> {
    use opentelemetry::trace::TraceContextExt as _;
    use tracing_opentelemetry::OpenTelemetrySpanExt as _;
    let context = tracing::Span::current().context();
    let binding = context.span();
    let span = binding.span_context();
    span.is_valid().then(|| {
        format!(
            "00-{}-{}-{:02x}",
            span.trace_id(),
            span.span_id(),
            span.trace_flags().to_u8()
        )
    })
}

/// The admin's steps Connect shows before the vendor's page, for the account
/// this connect chose: none when the app can't fail on them, or when its
/// accounts bring their own client, whose page stands in for them.
fn required_org_setup(app: &App, tenant: Option<&str>) -> Option<OrgSetup> {
    if app
        .tenant
        .as_ref()
        .is_some_and(|config| config.byo.is_some())
    {
        return None;
    }
    app.org_setup_for(tenant).filter(|setup| setup.required)
}

#[cfg(test)]
mod own_app_client_test {
    use super::*;

    fn client(id: &str, secret: &str) -> Client {
        Client {
            id: id.to_owned(),
            secret: Some(Zeroizing::new(secret.to_owned())),
            kind: ClientRegistration::OwnApp,
        }
    }

    fn secret_of(found: Option<&Client>) -> Option<&str> {
        found.and_then(|client| client.secret.as_deref().map(String::as_str))
    }

    // Was a bug: Docs and Sheets moved to Drive's client (2026-12-05), and
    // their older grants refreshed with the old client's id and the new
    // client's secret, which Google refuses: export answered unavailable.
    #[test]
    fn a_grant_refreshes_with_the_client_that_minted_it() {
        let current = client("drive-client", "drive-secret");
        let retired = [client("old-client", "old-secret")];
        assert_eq!(
            secret_of(own_app_client(Some(&current), &retired, "drive-client")),
            Some("drive-secret")
        );
        assert_eq!(
            secret_of(own_app_client(Some(&current), &retired, "old-client")),
            Some("old-secret")
        );
    }

    #[test]
    fn a_client_connect_no_longer_holds_finds_none() {
        let current = client("drive-client", "drive-secret");
        assert!(own_app_client(Some(&current), &[], "old-client").is_none());
        assert!(own_app_client(None, &[], "old-client").is_none());
        let retired = [client("old-client", "old-secret")];
        assert_eq!(
            secret_of(own_app_client(None, &retired, "old-client")),
            Some("old-secret")
        );
    }
}
