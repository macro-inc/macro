//! A customer's connections and users as the repository returns them, the
//! sealed grant Connect stores, and when a grant is refreshed.

use chrono::{DateTime, Duration, Utc};
use connect_core::domain::Grant;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroize;

/// One of a user's connections.
#[derive(Clone, Debug)]
pub struct Connection {
    /// The app connected.
    pub app_id: String,
    /// Whether its grant works.
    pub status: ConnectionStatus,
    /// The scopes the grant holds.
    pub scopes: Vec<String>,
    /// When the user first connected it.
    pub created_at: DateTime<Utc>,
    /// Why Connect marked it needs_reauth, when it knows: a `REAUTH_*` value.
    pub reauth_reason: Option<String>,
    /// What its stored grants say about its API, for `access`.
    pub api_leg: ApiLeg,
}

/// What a connection's stored grants say about whether it serves the
/// vendor's API, read the way token export reads them
/// (`oauth::connection_access`): who issued the MCP grant, and the status of
/// the hidden `<app>:api` row that holds a separate API grant or key, when
/// there is one.
#[derive(Clone, Debug, Default)]
pub struct ApiLeg {
    /// Who issued the MCP grant: an authorization server, or Connect's label
    /// for an `[api]` grant that serves the MCP too.
    pub issuer: Option<String>,
    /// The hidden `<app>:api` row's status, when there is one.
    pub api_row: Option<ConnectionStatus>,
}

/// What `connections.reauth_reason` holds: the vendor refused the grant, or
/// ended it when the same vendor account consented again for another user.
pub const REAUTH_VENDOR_REJECTED: &str = "vendor_rejected";
/// See [`REAUTH_VENDOR_REJECTED`]: the same vendor account consented again
/// for another user, which ended this grant.
pub const REAUTH_REPLACED_BY_NEW_CONSENT: &str = "replaced_by_new_consent";

/// One of a customer's connections, in a listing across its users.
pub struct ListedConnection {
    /// The connection.
    pub id: Uuid,
    /// The customer's id for the user.
    pub external_user_id: String,
    /// The app connected.
    pub app_id: String,
    /// Whether its grant works.
    pub status: ConnectionStatus,
    /// The scopes the grant holds.
    pub scopes: Vec<String>,
    /// When the user first connected it.
    pub created_at: DateTime<Utc>,
    /// When its grant last changed.
    pub updated_at: DateTime<Utc>,
    /// When the stored access token ends, when the vendor said.
    pub access_token_expires_at: Option<DateTime<Utc>>,
    /// Why Connect marked it needs_reauth, when it knows: a `REAUTH_*` value.
    pub reauth_reason: Option<String>,
    /// What its stored grants say about its API, for `access`.
    pub api_leg: ApiLeg,
}

/// A page of a customer's connections or users, as asked for.
pub struct ConnectionsFilter {
    /// Page size: 100 by default, 1 to 500.
    pub limit: Option<u16>,
    /// The previous page's `next_cursor`.
    pub cursor: Option<String>,
    /// Only this app's connections.
    pub app_id: Option<String>,
    /// Only connections with this status, as the wire spells it.
    pub status: Option<String>,
}

/// Where a page of connections starts: after this one, newest first.
pub struct ConnectionPosition {
    /// The last listed connection's creation time.
    pub created_at: DateTime<Utc>,
    /// The last listed connection.
    pub id: Uuid,
}

/// A page of a customer's connections.
pub struct ConnectionsPage {
    /// The connections, newest first.
    pub items: Vec<ListedConnection>,
    /// Where the next page starts, when there is one.
    pub next_cursor: Option<String>,
}

/// Where a page of users starts: after this one.
pub struct UserPosition {
    /// The last listed user's first connection time.
    pub first_connected_at: DateTime<Utc>,
    /// The last listed user.
    pub external_user_id: String,
}

/// One of a customer's users, with their connections.
pub struct ListedUser {
    /// The customer's id for the user.
    pub external_user_id: String,
    /// When they first connected an app.
    pub first_connected_at: DateTime<Utc>,
    /// Their connections.
    pub connections: Vec<ListedConnection>,
}

/// A page of a customer's users.
pub struct UsersPage {
    /// The users.
    pub items: Vec<ListedUser>,
    /// Where the next page starts, when there is one.
    pub next_cursor: Option<String>,
}

/// How many of a customer's connections to one app work.
pub struct AppConnectionsSummary {
    /// The app.
    pub app_id: String,
    /// Connections whose grant works.
    pub active: u64,
    /// Connections whose user must connect again.
    pub needs_reauth: u64,
}

/// A customer's connections at a glance.
pub struct ConnectionsSummary {
    /// Users with a connection.
    pub users: u64,
    /// Connections.
    pub connections: u64,
    /// Connections whose user must connect again.
    pub needs_reauth: u64,
    /// The same, per app.
    pub apps: Vec<AppConnectionsSummary>,
}

#[derive(Clone, Copy, Debug, strum::EnumString, strum::Display)]
#[strum(serialize_all = "snake_case")]
/// Whether a connection's grant works.
pub enum ConnectionStatus {
    /// It does.
    Active,
    /// The user must connect again.
    NeedsReauth,
}

/// The shortest refresh-token lifetime Connect believes; anything shorter is
/// a vendor misreporting, and would have Connect refresh on every call.
pub const MIN_REFRESH_TOKEN_LIFETIME: Duration = Duration::minutes(1);

/// How long before a refresh token ends Connect refreshes its grant, at most.
pub const REFRESH_TOKEN_LEAD: Duration = Duration::days(2);

/// When to refresh a grant whose refresh token, issued at `issued`, lasts
/// `lifetime` and is replaced on every refresh: [`REFRESH_TOKEN_LEAD`]
/// before it ends, or halfway through a lifetime shorter than twice that.
/// Netlify's seven-day tokens are refreshed after five days. `None` for a
/// lifetime under [`MIN_REFRESH_TOKEN_LIFETIME`].
pub fn refresh_by(issued: DateTime<Utc>, lifetime: Duration) -> Option<DateTime<Utc>> {
    if lifetime < MIN_REFRESH_TOKEN_LIFETIME {
        return None;
    }
    issued.checked_add_signed(lifetime - (lifetime / 2).min(REFRESH_TOKEN_LEAD))
}

/// A grant as sealed: what an envelope's plaintext holds. Zeroized on drop.
#[derive(Serialize, Deserialize)]
pub struct GrantData {
    /// The access token.
    pub access_token: String,
    /// The refresh token, when the vendor issued one.
    pub refresh_token: Option<String>,
    /// The token type, `Bearer` for most vendors.
    pub token_type: String,
    /// When the access token ends, when the vendor said.
    pub expires_at: Option<DateTime<Utc>>,
    /// The scopes the grant holds.
    pub scopes: Vec<String>,
}

impl From<GrantData> for Grant {
    fn from(mut data: GrantData) -> Self {
        Self {
            access_token: std::mem::take(&mut data.access_token),
            refresh_token: data.refresh_token.take(),
            token_type: std::mem::take(&mut data.token_type),
            expires_at: data.expires_at,
            scopes: std::mem::take(&mut data.scopes),
            refresh_by: None,
        }
    }
}

impl From<&Grant> for GrantData {
    fn from(grant: &Grant) -> Self {
        Self {
            access_token: grant.access_token.clone(),
            refresh_token: grant.refresh_token.clone(),
            token_type: grant.token_type.clone(),
            expires_at: grant.expires_at,
            scopes: grant.scopes.clone(),
        }
    }
}

impl Drop for GrantData {
    fn drop(&mut self) {
        self.access_token.zeroize();
        if let Some(refresh_token) = &mut self.refresh_token {
            refresh_token.zeroize();
        }
        self.token_type.zeroize();
        for scope in &mut self.scopes {
            scope.zeroize();
        }
    }
}

/// A secret sealed with a data key that KMS wraps, as stored.
pub struct Envelope {
    /// The sealed secret.
    pub ciphertext: Vec<u8>,
    /// The AES-GCM nonce.
    pub nonce: Vec<u8>,
    /// The data key, wrapped by KMS.
    pub encrypted_data_key: Vec<u8>,
    /// The KMS key that wrapped it.
    pub kms_key_id: String,
    /// The sealing scheme's version.
    pub encryption_version: i16,
    /// The grant's access token expiry, in the clear for listings.
    pub access_token_expires_at: Option<DateTime<Utc>>,
    /// The grant's [`Grant::refresh_by`], in the clear so a sweep can find it.
    pub refresh_by: Option<DateTime<Utc>>,
}

/// A connection's sealed grant.
pub struct StoredGrant {
    /// The connection, which the grant's encryption context names.
    pub connection_id: Uuid,
    /// The sealed grant.
    pub envelope: Envelope,
}
