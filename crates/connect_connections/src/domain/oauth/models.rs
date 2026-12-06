//! The OAuth flow's records and results: what the repository stores and
//! returns, and what the service hands its callers.

use chrono::{DateTime, Utc};
use connect_registry::{ClientRegistration, OrgSetup};
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::domain::{Envelope, StoredGrant};
use connect_core::domain::{Error, Grant};

/// A connection whose grant must be refreshed before its refresh token ends.
pub struct DueGrant {
    /// The customer the connection belongs to.
    pub customer_id: Uuid,
    /// The customer's `external_user_id` for the user.
    pub user_id: String,
    /// The connection's app, or its hidden `<app>:api` row.
    pub app_id: String,
}

/// The OAuth client a consent or refresh uses at the vendor.
#[derive(Clone)]
pub struct Client {
    /// The client id the vendor knows.
    pub id: String,
    /// Its secret, for a confidential client.
    pub secret: Option<Zeroizing<String>>,
    /// How Connect came by the client.
    pub kind: ClientRegistration,
}

/// A previous public host that still serves, and the apps whose vendor knows
/// only its callback. Those apps keep sending it until their console changes.
#[derive(Clone)]
pub struct LegacyHost {
    /// The previous public URL.
    pub url: Url,
    /// The apps whose vendor still sends their callback there.
    pub callback_apps: Vec<String>,
}

/// What the setup page needs for an app connected through the user's own app.
pub struct CustomerAppSetup {
    /// Slack's prefilled link for creating the app from Connect's manifest.
    pub manifest_url: String,
    /// The client the user set up before, which they may keep.
    pub stored_client_id: Option<String>,
}

/// What the page before the vendor needs for an app its org's admin must set up.
pub struct RequiredOrgSetup {
    /// The app's display name.
    pub app_name: String,
    /// The admin's steps, from the registry.
    pub setup: OrgSetup,
    /// The URL the admin adds to the vendor's allowlist, when the steps ask
    /// for one.
    pub allowlist_url: Option<String>,
}

/// What the connect page needs for an app whose address differs per account.
pub struct TenantSetup {
    /// The app's display name.
    pub app_name: String,
    /// What the vendor calls an account, for the field's label.
    pub label: String,
    /// How the user finds theirs.
    pub help: String,
    /// The account the user connected last, offered again.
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
    /// The app's display name.
    pub app_name: String,
    /// The tenant's MCP address; the connection URL is this plus an id.
    pub mcp_url: String,
    /// The admin's steps, from the registry.
    pub setup: OrgSetup,
    /// The redirect URL the admin gives the vendor, when the steps ask for one.
    pub allowlist_url: Option<String>,
    /// The client the account already connects through.
    pub stored_client_id: Option<String>,
}

/// What the connect page needs to take the user's own key for an app whose
/// API takes only keys.
pub struct ApiKeySetup {
    /// The app's display name.
    pub app_name: String,
    /// What the vendor calls the key, for the field's label.
    pub label: String,
    /// How the user creates one.
    pub help: String,
    /// The vendor's page for creating keys.
    pub settings_url: String,
    /// How every key starts, when the vendor's keys have a fixed prefix.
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
    /// The account's client id.
    pub client_id: String,
    /// The account's MCP connection URL.
    pub mcp_url: String,
    /// The client secret, sealed.
    pub secret: Envelope,
}

/// The vendor account a user connected.
pub struct ConnectedTenant {
    /// The account, as the app's registry entry normalizes it.
    pub tenant: String,
    /// The account's own connection URL, when the grant was made for one.
    pub mcp_url: Option<String>,
}

/// The user's own app's client, for an app connected through one.
pub struct CustomerAppRecord {
    /// The app's client id.
    pub client_id: String,
    /// The client secret, sealed.
    pub secret: Envelope,
}

/// A company's registered client; replaced rows remain available to old grants.
pub struct CustomerClientRecord {
    /// The client id.
    pub client_id: String,
    /// The client secret, sealed.
    pub secret: Envelope,
}

/// What a vendor's authorization server metadata says Connect can use.
pub struct Metadata {
    /// The authorization server's issuer.
    pub issuer: String,
    /// It takes a client metadata document's URL as a client id.
    pub supports_cimd: bool,
    /// It registers clients dynamically.
    pub supports_dcr: bool,
}

/// Where to send the user for consent, and what the callback checks.
pub struct Authorization {
    /// The vendor's authorization URL.
    pub url: String,
    /// The OAuth `state` in it.
    pub state: String,
    /// The PKCE verifier the code exchange sends.
    pub verifier: Zeroizing<String>,
}

/// A connect session: one user's link to connect one app.
pub struct Session {
    /// The bearer token in the connect link. Never logged.
    pub token: String,
    /// The customer that created it.
    pub customer_id: Uuid,
    /// The customer's `external_user_id` for the user.
    pub user_id: String,
    /// The app to connect.
    pub app_id: String,
    /// Where the user goes when the connect ends.
    pub redirect_url: String,
    /// When the link stops working.
    pub expires_at: DateTime<Utc>,
    /// The W3C context of the span that created it, for the later steps.
    pub traceparent: Option<String>,
    /// The vendor account chosen in it, for an app with one per account.
    pub tenant: Option<String>,
}

/// One consent at a vendor, from authorize to its callback.
pub struct OAuthState {
    /// The OAuth `state` the vendor sends back. Never logged.
    pub state: String,
    /// The customer the connection is for.
    pub customer_id: Uuid,
    /// The customer's `external_user_id` for the user.
    pub user_id: String,
    /// The app, or its hidden `<app>:api` row for an API leg.
    pub app_id: String,
    /// Where the user goes when the connect ends.
    pub redirect_url: String,
    /// The OAuth client the consent is for.
    pub client_id: String,
    /// The authorization server's issuer, or Connect's label for an API leg.
    pub issuer: String,
    /// How Connect came by the client.
    pub kind: ClientRegistration,
    /// The PKCE verifier, sealed.
    pub verifier: Envelope,
    /// When the callback stops being taken.
    pub expires_at: DateTime<Utc>,
    /// The W3C context of the authorize span, which the callback continues.
    pub traceparent: Option<String>,
    /// The vendor account the consent is for.
    pub tenant: Option<String>,
    /// The connect session it came from. Never logged.
    pub session_token: Option<String>,
    /// When the user was sent to the vendor.
    pub created_at: DateTime<Utc>,
}

/// A callback's state, taken so it is used once.
pub enum TakenState {
    /// First use, in time.
    Valid(OAuthState),
    /// First use, too late.
    Expired(OAuthState),
    /// Used before.
    Reused(OAuthState),
}

impl TakenState {
    /// The state taken, whatever became of it.
    pub fn state(&self) -> &OAuthState {
        match self {
            Self::Valid(state) | Self::Expired(state) | Self::Reused(state) => state,
        }
    }
}

/// A client Connect registered at a vendor, as stored.
pub struct OAuthClientRecord {
    /// The client id.
    pub id: String,
    /// The client secret, sealed, for a confidential client.
    pub secret: Option<Envelope>,
}

/// A connection's grant as stored, read under its lock.
pub struct LockedGrantRecord {
    /// The sealed grant and its connection.
    pub stored: StoredGrant,
    /// The user must connect again.
    pub needs_reauth: bool,
    /// The scopes the grant holds.
    pub scopes: Vec<String>,
    /// The authorization server that issued it.
    pub issuer: Option<String>,
    /// The OAuth client it was issued to.
    pub client_id: Option<String>,
    /// How Connect came by that client.
    pub kind: Option<ClientRegistration>,
}

/// A grant whose connection a disconnect just deleted.
pub struct DeletedGrant {
    /// The deleted connection.
    pub connection_id: Uuid,
    /// Its grant, sealed.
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
    /// The client's id.
    pub client_id: Option<String>,
    /// How Connect came by the client.
    pub kind: Option<ClientRegistration>,
}

/// What came of a disconnect.
pub struct Disconnected {
    /// The vendor revoked the grant too.
    pub vendor_grant_revoked: bool,
}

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
    /// The workspace.
    pub team_id: String,
    /// The user who installed it.
    pub slack_user_id: String,
    /// The bot token, `xoxb-...`. Never logged, never shown.
    pub token: Zeroizing<String>,
}

/// A connection's Slack bot as stored: its token sealed like a grant, under a
/// context of its own.
pub struct SealedSlackBot {
    /// The user's `slack` connection.
    pub connection_id: Uuid,
    /// The workspace.
    pub team_id: String,
    /// The user who installed it.
    pub slack_user_id: String,
    /// The bot token, sealed.
    pub envelope: Envelope,
}

/// Why a grant refresh failed.
#[derive(Debug, thiserror::Error)]
pub enum RefreshError {
    /// The vendor refused the refresh token: the user must connect again.
    #[error("refresh grant rejected")]
    InvalidGrant,
    /// The vendor's token endpoint failed, not refused: no answer, a 408, a
    /// 429 or a 5xx. The grant stands, and trying again may work, but not
    /// before `retry_after` when the vendor sent one.
    #[error("vendor token endpoint unavailable")]
    Unavailable {
        /// How long the vendor asked to wait.
        retry_after: Option<std::time::Duration>,
    },
    /// Anything else, Connect's or the vendor's.
    #[error(transparent)]
    Other(Error),
}

/// Why a revocation failed. Goes in logs, so it never carries a vendor's body.
#[derive(Debug, thiserror::Error)]
pub enum RevokeError {
    /// The vendor answered with this non-2xx status.
    #[error("vendor answered {0}")]
    Rejected(u16),
    /// A 2xx whose body says the revocation failed: Slack's `ok: false`.
    #[error("vendor declined")]
    Declined,
    /// The vendor authenticates the client, and the grant's is unknown.
    #[error("no OAuth client to revoke with")]
    NoClient,
    /// No answer, after the retries.
    #[error("vendor unreachable")]
    Unreachable,
    /// The stored grant couldn't be opened to revoke it.
    #[error("grant could not be opened")]
    Cipher,
}

impl RevokeError {
    /// What a revocation span records as its `outcome` for this failure.
    pub fn outcome(&self) -> &'static str {
        match self {
            Self::Rejected(_) => "rejected",
            Self::Declined => "declined",
            Self::NoClient => "no_client",
            Self::Unreachable => "unreachable",
            Self::Cipher => "cipher",
        }
    }
}

/// A new connect session, as the customer sees it.
pub struct CreatedSession {
    /// The link the user opens to connect.
    pub connect_url: String,
    /// When the link stops working.
    pub expires_at: DateTime<Utc>,
}
