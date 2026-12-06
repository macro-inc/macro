use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("connection not found")]
    NotFound,
    #[error("connection needs reauthorization")]
    NeedsReauth,
    #[error("invalid customer key")]
    InvalidKey,
    #[error("storage failed: {0}")]
    Storage(rootcause::Report),
    #[error("grant encryption failed")]
    Cipher,
    #[error("invalid request: {0}")]
    InvalidRequest(&'static str),
    #[error("OAuth operation failed")]
    OAuth,
    #[error("authorization state not found")]
    InvalidState,
    #[error("conflict: {0}")]
    Conflict(&'static str),
}

pub struct CustomerApiKey(Zeroizing<String>);

impl CustomerApiKey {
    pub fn new(value: String) -> Result<Self, Error> {
        let value = Zeroizing::new(value);
        let (id, secret) = value
            .strip_prefix("ck_")
            .and_then(|rest| rest.split_once('_'))
            .ok_or(Error::InvalidKey)?;
        if Uuid::parse_str(id).is_err()
            || secret.len() != 43
            || !secret
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        {
            return Err(Error::InvalidKey);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl std::fmt::Debug for CustomerApiKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("CustomerApiKey([REDACTED])")
    }
}

impl std::ops::Deref for CustomerApiKey {
    type Target = str;
    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}

#[derive(Clone, Debug)]
pub struct Connection {
    pub app_id: String,
    pub status: ConnectionStatus,
    pub scopes: Vec<String>,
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
    pub issuer: Option<String>,
    pub api_row: Option<ConnectionStatus>,
}

/// What `connections.reauth_reason` holds: the vendor refused the grant, or
/// ended it when the same vendor account consented again for another user.
pub const REAUTH_VENDOR_REJECTED: &str = "vendor_rejected";
pub const REAUTH_REPLACED_BY_NEW_CONSENT: &str = "replaced_by_new_consent";

pub struct ListedConnection {
    pub id: Uuid,
    pub external_user_id: String,
    pub app_id: String,
    pub status: ConnectionStatus,
    pub scopes: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub access_token_expires_at: Option<DateTime<Utc>>,
    pub reauth_reason: Option<String>,
    pub api_leg: ApiLeg,
}

pub struct ConnectionsFilter {
    pub limit: Option<u16>,
    pub cursor: Option<String>,
    pub app_id: Option<String>,
    pub status: Option<String>,
}

pub struct ConnectionPosition {
    pub created_at: DateTime<Utc>,
    pub id: Uuid,
}

pub struct ConnectionsPage {
    pub items: Vec<ListedConnection>,
    pub next_cursor: Option<String>,
}

pub struct UserPosition {
    pub first_connected_at: DateTime<Utc>,
    pub external_user_id: String,
}

pub struct ListedUser {
    pub external_user_id: String,
    pub first_connected_at: DateTime<Utc>,
    pub connections: Vec<ListedConnection>,
}

pub struct UsersPage {
    pub items: Vec<ListedUser>,
    pub next_cursor: Option<String>,
}

pub struct AppConnectionsSummary {
    pub app_id: String,
    pub active: u64,
    pub needs_reauth: u64,
}

pub struct ConnectionsSummary {
    pub users: u64,
    pub connections: u64,
    pub needs_reauth: u64,
    pub apps: Vec<AppConnectionsSummary>,
}

#[derive(Clone, Copy, Debug, strum::EnumString, strum::Display)]
#[strum(serialize_all = "snake_case")]
pub enum ConnectionStatus {
    Active,
    NeedsReauth,
}

pub struct Grant {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub token_type: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub scopes: Vec<String>,
    /// When Connect refreshes the grant even if nobody uses it, because its
    /// refresh token ends soon after (see [`refresh_by`]). `None`: its refresh
    /// token has no lifetime Connect knows, or doesn't roll. Stored beside
    /// the ciphertext, as `grants.refresh_by`, not in it.
    pub refresh_by: Option<DateTime<Utc>>,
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

impl std::fmt::Debug for Grant {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Grant([REDACTED])")
    }
}

impl Drop for Grant {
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

#[derive(Serialize, Deserialize)]
pub struct GrantData {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub token_type: String,
    pub expires_at: Option<DateTime<Utc>>,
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

pub struct Envelope {
    pub ciphertext: Vec<u8>,
    pub nonce: Vec<u8>,
    pub encrypted_data_key: Vec<u8>,
    pub kms_key_id: String,
    pub encryption_version: i16,
    pub access_token_expires_at: Option<DateTime<Utc>>,
    /// The grant's [`Grant::refresh_by`], in the clear so a sweep can find it.
    pub refresh_by: Option<DateTime<Utc>>,
}

pub struct StoredGrant {
    pub connection_id: Uuid,
    pub envelope: Envelope,
}

#[async_trait::async_trait]
pub trait GrantCipher: Send + Sync {
    async fn seal(
        &self,
        customer_id: Uuid,
        connection_id: Uuid,
        grant: &Grant,
    ) -> Result<Envelope, Error>;
    async fn open(
        &self,
        customer_id: Uuid,
        connection_id: Uuid,
        envelope: &Envelope,
    ) -> Result<Grant, Error>;
}

#[async_trait::async_trait]
pub trait Repository: accounts::AccountRepository {
    /// The key's customer. Requests authenticate through `authenticate_key`.
    #[cfg(test)]
    async fn authenticate(&self, key: &str) -> Result<Uuid, Error>;
    async fn list(&self, customer_id: Uuid, user_id: &str) -> Result<Vec<Connection>, Error>;
    async fn list_customer_connections(
        &self,
        customer_id: Uuid,
        limit: i64,
        position: Option<ConnectionPosition>,
        app_id: Option<&str>,
        status: Option<ConnectionStatus>,
    ) -> Result<Vec<ListedConnection>, Error>;
    async fn list_users(
        &self,
        customer_id: Uuid,
        limit: i64,
        position: Option<UserPosition>,
        app_id: Option<&str>,
        status: Option<ConnectionStatus>,
    ) -> Result<Vec<ListedUser>, Error>;
    async fn connections_summary(&self, customer_id: Uuid) -> Result<ConnectionsSummary, Error>;
    #[cfg(test)]
    async fn grant(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<StoredGrant>, Error>;
}

pub struct Service {
    repository: std::sync::Arc<dyn Repository>,
    operator_key_hashes: Vec<[u8; 32]>,
    /// The operator API's second factor. Without it there is no operator API.
    operator_totp: Option<std::sync::Arc<connect_platform::Totp>>,
}

impl Service {
    pub fn new(repository: std::sync::Arc<dyn Repository>) -> Self {
        Self {
            repository,
            operator_key_hashes: Vec::new(),
            operator_totp: None,
        }
    }

    /// SHA-256 of each operator key this deployment accepts. With none, there
    /// is no operator API.
    pub fn with_operator_key_hashes(mut self, hashes: Vec<[u8; 32]>) -> Self {
        self.operator_key_hashes = hashes;
        self
    }

    /// The TOTP secret every operator request must also prove, in
    /// `x-connect-operator-otp`.
    pub fn with_operator_totp(mut self, totp: std::sync::Arc<connect_platform::Totp>) -> Self {
        self.operator_totp = Some(totp);
        self
    }

    /// Whether this deployment has an operator API: keys, and the second
    /// factor they need. One without the other fails closed.
    pub fn has_operator_api(&self) -> bool {
        !self.operator_key_hashes.is_empty() && self.operator_totp.is_some()
    }

    /// Both factors: one of the operator keys, and the current TOTP code.
    /// Both are always checked, so the timing says nothing about which failed.
    pub fn is_operator(&self, key: &str, otp: &str) -> bool {
        let key_ok = self.is_operator_key(key);
        let otp_ok = self
            .operator_totp
            .as_ref()
            .is_some_and(|totp| totp.verify_now(otp));
        key_ok & otp_ok
    }

    /// Whether `key` is one of the operator keys. Every hash is compared, in
    /// constant time, so the answer's timing says nothing about which.
    pub fn is_operator_key(&self, key: &str) -> bool {
        use sha2::Digest as _;
        use subtle::ConstantTimeEq as _;
        let actual = sha2::Sha256::digest(key.as_bytes());
        let matched = self
            .operator_key_hashes
            .iter()
            .fold(subtle::Choice::from(0), |matched, hash| {
                matched | actual[..].ct_eq(hash)
            });
        bool::from(matched)
    }

    pub async fn authenticate(&self, key: &str) -> Result<accounts::AuthenticatedKey, Error> {
        self.repository.authenticate_key(key).await
    }

    pub fn accounts(&self) -> &dyn accounts::AccountRepository {
        &*self.repository
    }

    #[tracing::instrument(name = "connect.connections.list", skip_all, fields(customer_id = %customer_id, external_user_hash = %hash_user(user_id), outcome), err)]
    pub async fn list(&self, customer_id: Uuid, user_id: &str) -> Result<Vec<Connection>, Error> {
        let result = self.repository.list(customer_id, user_id).await;
        tracing::Span::current().record("outcome", if result.is_ok() { "ok" } else { "error" });
        result
    }

    #[tracing::instrument(name = "connect.connections.list_customer", skip_all, fields(customer_id = %customer_id, count, outcome), err)]
    pub async fn list_customer_connections(
        &self,
        customer_id: Uuid,
        filter: ConnectionsFilter,
    ) -> Result<ConnectionsPage, Error> {
        let limit = usize::from(filter.limit.unwrap_or(100));
        if !(1..=500).contains(&limit) {
            return Err(Error::InvalidRequest("invalid_limit"));
        }
        if filter
            .app_id
            .as_ref()
            .is_some_and(|app_id| connect_registry::AppId::parse(app_id).is_err())
        {
            return Err(Error::InvalidRequest("invalid_app_id"));
        }
        let status = filter
            .status
            .as_deref()
            .map(str::parse::<ConnectionStatus>)
            .transpose()
            .map_err(|_| Error::InvalidRequest("invalid_status"))?;
        let position = filter
            .cursor
            .as_deref()
            .map(|cursor| {
                let bytes = URL_SAFE_NO_PAD
                    .decode(cursor)
                    .map_err(|_| Error::InvalidRequest("invalid_cursor"))?;
                let value = std::str::from_utf8(&bytes)
                    .map_err(|_| Error::InvalidRequest("invalid_cursor"))?;
                let (time, id) = value
                    .split_once('|')
                    .ok_or(Error::InvalidRequest("invalid_cursor"))?;
                Ok::<_, Error>(ConnectionPosition {
                    created_at: DateTime::parse_from_rfc3339(time)
                        .map_err(|_| Error::InvalidRequest("invalid_cursor"))?
                        .with_timezone(&Utc),
                    id: Uuid::parse_str(id).map_err(|_| Error::InvalidRequest("invalid_cursor"))?,
                })
            })
            .transpose()?;
        let mut items = self
            .repository
            .list_customer_connections(
                customer_id,
                i64::try_from(limit + 1).map_err(|_| Error::InvalidRequest("invalid_limit"))?,
                position,
                filter.app_id.as_deref(),
                status,
            )
            .await?;
        let has_more = items.len() > limit;
        items.truncate(limit);
        let next_cursor = if has_more {
            items.last().map(|item| {
                URL_SAFE_NO_PAD.encode(format!("{}|{}", item.created_at.to_rfc3339(), item.id))
            })
        } else {
            None
        };
        tracing::Span::current().record("count", items.len());
        tracing::Span::current().record("outcome", "ok");
        Ok(ConnectionsPage { items, next_cursor })
    }

    #[tracing::instrument(name = "connect.users.list", skip_all, fields(customer_id = %customer_id, count, outcome), err)]
    pub async fn list_users(
        &self,
        customer_id: Uuid,
        filter: ConnectionsFilter,
    ) -> Result<UsersPage, Error> {
        let limit = usize::from(filter.limit.unwrap_or(100));
        if !(1..=500).contains(&limit) {
            return Err(Error::InvalidRequest("invalid_limit"));
        }
        if filter
            .app_id
            .as_ref()
            .is_some_and(|app_id| connect_registry::AppId::parse(app_id).is_err())
        {
            return Err(Error::InvalidRequest("invalid_app_id"));
        }
        let status = filter
            .status
            .as_deref()
            .map(str::parse::<ConnectionStatus>)
            .transpose()
            .map_err(|_| Error::InvalidRequest("invalid_status"))?;
        let position = filter
            .cursor
            .as_deref()
            .map(|cursor| {
                let bytes = URL_SAFE_NO_PAD
                    .decode(cursor)
                    .map_err(|_| Error::InvalidRequest("invalid_cursor"))?;
                let value = std::str::from_utf8(&bytes)
                    .map_err(|_| Error::InvalidRequest("invalid_cursor"))?;
                let (time, external_user_id) = value
                    .split_once('|')
                    .ok_or(Error::InvalidRequest("invalid_cursor"))?;
                if external_user_id.is_empty() {
                    return Err(Error::InvalidRequest("invalid_cursor"));
                }
                Ok(UserPosition {
                    first_connected_at: DateTime::parse_from_rfc3339(time)
                        .map_err(|_| Error::InvalidRequest("invalid_cursor"))?
                        .with_timezone(&Utc),
                    external_user_id: external_user_id.to_owned(),
                })
            })
            .transpose()?;
        let mut items = self
            .repository
            .list_users(
                customer_id,
                i64::try_from(limit + 1).map_err(|_| Error::InvalidRequest("invalid_limit"))?,
                position,
                filter.app_id.as_deref(),
                status,
            )
            .await?;
        let has_more = items.len() > limit;
        items.truncate(limit);
        let next_cursor = if has_more {
            items.last().map(|item| {
                URL_SAFE_NO_PAD.encode(format!(
                    "{}|{}",
                    item.first_connected_at.to_rfc3339(),
                    item.external_user_id
                ))
            })
        } else {
            None
        };
        tracing::Span::current().record("count", items.len());
        tracing::Span::current().record("outcome", "ok");
        Ok(UsersPage { items, next_cursor })
    }

    #[tracing::instrument(name = "connect.connections.summary", skip_all, fields(customer_id = %customer_id, users, connections, outcome), err)]
    pub async fn connections_summary(
        &self,
        customer_id: Uuid,
    ) -> Result<ConnectionsSummary, Error> {
        let summary = self.repository.connections_summary(customer_id).await?;
        tracing::Span::current().record("users", summary.users);
        tracing::Span::current().record("connections", summary.connections);
        tracing::Span::current().record("outcome", "ok");
        Ok(summary)
    }
}

pub mod accounts;
pub mod funnel;
pub mod oauth;
pub mod vendor;

/// An app id as a log or trace field: ids are short lowercase words, so
/// anything else is a caller's junk and is logged as `invalid`, never raw,
/// where a newline would forge a log line.
pub(crate) fn log_app_id(app_id: &str) -> &str {
    let well_formed = !app_id.is_empty()
        && app_id.len() <= 64
        && app_id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'-'
        });
    if well_formed { app_id } else { "invalid" }
}

fn hash_user(user_id: &str) -> String {
    use sha2::Digest as _;
    format!("{:x}", sha2::Sha256::digest(user_id.as_bytes()))
}
