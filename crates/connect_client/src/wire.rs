//! Shared JSON bodies for Macro Connect's customer-facing routes.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use zeroize::Zeroize as _;

/// An app in Connect's catalog.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct CatalogEntry {
    /// Stable app identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Short capabilities description.
    pub description: String,
    /// Access methods, such as `mcp`.
    pub access: Vec<String>,
    /// Who serves the app's MCP. An `api` connector is Connect's own server
    /// over the vendor's regular API, not the vendor's MCP.
    #[serde(default)]
    pub connector: Connector,
    /// Whether the app can be connected today.
    pub status: CatalogStatus,
    /// Exactly how Connect obtains an OAuth client.
    pub client_registration: ClientRegistration,
    /// The connecting customer brings their own vendor app, because the vendor
    /// refuses Connect's outside its home workspace.
    pub customer_app: bool,
    /// Coarse label for `client_registration`, which says more. Absent for
    /// API-key and customer-app registrations.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oauth_client: Option<OAuthClient>,
    /// Scopes requested from the vendor's MCP authorization server.
    pub scopes: Vec<String>,
    /// Scopes requested for the vendor's API; empty unless `access` has `api`.
    pub api_scopes: Vec<String>,
    /// How the vendor's API is authorized; present when `access` has `api`.
    /// `api_key`: the vendor has no OAuth for its API, so the user gives
    /// Connect a key of theirs during connect and the token export returns it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_auth: Option<ApiAuth>,
    /// Date Connect last probed the vendor's OAuth metadata.
    pub probed: NaiveDate,
    /// Vendor-owned MCP server URL. Empty for an `api` connector, which has
    /// none; every app's MCP is reached through Connect's gateway.
    pub mcp_url: String,
    /// Connect-served icon path when an official SVG is available.
    pub icon_url: Option<String>,
    /// Pipedream Connect app slugs this app replaces, for customers migrating
    /// connections off Pipedream. Empty when there is no equivalent.
    #[serde(default)]
    pub pipedream_app_slugs: Vec<String>,
    /// Setup an admin of the user's organization must do at the vendor; show it
    /// to the user. Absent when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org_setup: Option<OrgSetup>,
}

/// How a catalog app's API is authorized.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApiAuth {
    /// An OAuth grant: the vendor's own API consent, or the MCP grant when
    /// the vendor's API takes it.
    Oauth,
    /// A key the user created at the vendor; it doesn't expire or refresh.
    ApiKey,
}

/// Setup an admin of the user's organization must do at the vendor.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
pub struct OrgSetup {
    /// One sentence on what the admin does and what happens without it.
    pub summary: String,
    /// The steps, in order.
    pub steps: Vec<String>,
    /// Where the admin does it.
    pub settings_url: String,
    /// Connecting fails until this is done. Otherwise it works with less access.
    pub required: bool,
    /// The URL the admin adds, when a step adds one. Differs per deployment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowlist_url: Option<String>,
}

/// Whether a catalog app can be connected today.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CatalogStatus {
    /// Available to connect.
    Live,
    /// Awaiting vendor approval or conformance; connecting fails.
    Pending,
}

/// Who serves an app's MCP.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Connector {
    /// The vendor's own MCP server.
    #[default]
    VendorMcp,
    /// Connect's own MCP server over the vendor's regular API.
    Api,
}

/// Exactly how Connect obtains a vendor OAuth client.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClientRegistration {
    /// Client ID metadata document.
    Cimd,
    /// Dynamic client registration.
    Dcr,
    /// Connect's own pre-registered vendor OAuth app.
    OwnApp,
    /// An API key, when the vendor offers no OAuth.
    ApiKey,
    /// The connecting customer's own vendor app.
    CustomerApp,
}

impl ClientRegistration {
    /// The value used on the wire and in the catalog's filter.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cimd => "cimd",
            Self::Dcr => "dcr",
            Self::OwnApp => "own_app",
            Self::ApiKey => "api_key",
            Self::CustomerApp => "customer_app",
        }
    }
}

/// Which catalog apps to list, by status.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CatalogStatusFilter {
    /// Only apps available to connect. The API's default.
    #[default]
    Live,
    /// Only apps not available yet.
    Pending,
    /// Every app in the registry.
    All,
}

impl CatalogStatusFilter {
    /// The value used in the catalog's filter.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Pending => "pending",
            Self::All => "all",
        }
    }
}

/// Filters for listing the catalog.
#[derive(Clone, Debug, Default)]
pub struct CatalogQuery {
    /// Restrict by status.
    pub status: CatalogStatusFilter,
    /// Restrict to an access method, `mcp` or `api`.
    pub access: Option<String>,
    /// Restrict to a client registration.
    pub client_registration: Option<ClientRegistration>,
}

/// How Connect obtains a vendor OAuth client.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OAuthClient {
    /// Connect registers and manages its own vendor OAuth app.
    ManagedOauthApp,
    /// The vendor authorization server registers Connect's client.
    Dcr,
}

/// Body for creating a browser connect session.
#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct ConnectSessionRequest {
    /// Customer's user identifier.
    #[serde(alias = "externalUserId")]
    pub external_user_id: String,
    /// App to connect.
    #[serde(alias = "appId")]
    pub app_id: String,
    /// Where the user lands afterwards, with `status`, `app_id`, and on
    /// failure `reason` in the query. Its origin must be one of the account's
    /// redirect origins. Left out, the user lands on Connect's own page.
    #[serde(
        default,
        alias = "redirectUrl",
        skip_serializing_if = "Option::is_none"
    )]
    pub redirect_url: Option<String>,
}

/// URL and expiration of a browser connect session.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct ConnectSessionResponse {
    /// URL for the user's browser to visit.
    pub connect_url: String,
    /// Session expiration.
    pub expires_at: DateTime<Utc>,
}

/// One of a customer's user connections.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    /// Stable app identifier.
    pub app_id: String,
    /// Whether the grant can be used.
    pub status: ConnectionStatus,
    /// Granted OAuth scopes.
    pub scopes: Vec<String>,
    /// Creation time.
    pub created_at: DateTime<Utc>,
    /// Why Connect marked the connection needs_reauth, when it knows:
    /// `vendor_rejected` (the vendor refused the grant, as on a refresh), or
    /// `replaced_by_new_consent` (the vendor ended this grant when the same
    /// vendor account connected again for another user). Absent while active
    /// and for older marks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reauth_reason: Option<String>,
    /// What this connection serves while active: `mcp`, and `api` when token
    /// export hands over a grant for calling the vendor's API. Read from the
    /// user's stored grants, not the catalog: an app whose catalog `access`
    /// has `api` still leaves it out here when this user's API grant or key
    /// is missing or stale (Granola connected without its key), and then
    /// export answers 409 `needs_reauth`. Empty from a server that predates
    /// the field.
    #[serde(default)]
    pub access: Vec<String>,
}

impl Connection {
    /// Whether the vendor's API can be called for this connection now:
    /// active, with `api` in its `access`.
    pub fn serves_api(&self) -> bool {
        serves_api(self.status, &self.access)
    }
}

impl ListedConnection {
    /// Whether the vendor's API can be called for this connection now:
    /// active, with `api` in its `access`.
    pub fn serves_api(&self) -> bool {
        serves_api(self.status, &self.access)
    }
}

fn serves_api(status: ConnectionStatus, access: &[String]) -> bool {
    matches!(status, ConnectionStatus::Active) && access.iter().any(|kind| kind == "api")
}

/// Filters and paging for a customer's connections.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ConnectionsQuery {
    /// Page size; defaults to 100 and cannot exceed 500.
    pub limit: Option<u16>,
    /// Opaque cursor from a prior page.
    pub cursor: Option<String>,
    /// Restrict results to an app.
    pub app_id: Option<String>,
    /// Restrict results to a connection status.
    pub status: Option<ConnectionStatus>,
}

/// A connection and its owning customer's opaque user identifier.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListedConnection {
    /// Customer-provided user identifier.
    pub external_user_id: String,
    /// Stable app identifier.
    pub app_id: String,
    /// Current usability.
    pub status: ConnectionStatus,
    /// Granted OAuth scopes.
    pub scopes: Vec<String>,
    /// Creation time.
    pub created_at: DateTime<Utc>,
    /// Last connection update.
    pub updated_at: DateTime<Utc>,
    /// Access token expiration, when known.
    pub access_token_expires_at: Option<DateTime<Utc>>,
    /// Why Connect marked the connection needs_reauth, when it knows:
    /// `vendor_rejected` (the vendor refused the grant, as on a refresh), or
    /// `replaced_by_new_consent` (the vendor ended this grant when the same
    /// vendor account connected again for another user). Absent while active
    /// and for older marks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reauth_reason: Option<String>,
    /// What this connection serves while active: `mcp`, and `api` when token
    /// export hands over a grant for calling the vendor's API. Read from the
    /// user's stored grants, not the catalog: an app whose catalog `access`
    /// has `api` still leaves it out here when this user's API grant or key
    /// is missing or stale (Granola connected without its key), and then
    /// export answers 409 `needs_reauth`. Empty from a server that predates
    /// the field.
    #[serde(default)]
    pub access: Vec<String>,
}

/// One page of customer connections.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionsPage {
    /// Connections in descending creation order.
    pub items: Vec<ListedConnection>,
    /// Opaque position for the next page, or null when complete.
    pub next_cursor: Option<String>,
}

/// Filters and paging for a customer's connected users.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct UsersQuery {
    /// Number of users per page; defaults to 100 and cannot exceed 500.
    pub limit: Option<u16>,
    /// Opaque cursor from a prior page.
    pub cursor: Option<String>,
    /// Select users with a matching app connection.
    pub app_id: Option<String>,
    /// Select users with a matching connection status.
    pub status: Option<ConnectionStatus>,
}

/// A customer user and all of their connections.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListedUser {
    /// Customer-provided user identifier.
    pub external_user_id: String,
    /// Creation time of the user's first connection.
    pub first_connected_at: DateTime<Utc>,
    /// Every connection of the user, ordered by app ID.
    pub connections: Vec<ListedConnection>,
}

/// One page of connected users.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsersPage {
    /// Users ordered by first connection time, newest first, then user ID descending.
    pub items: Vec<ListedUser>,
    /// Opaque position for the next page, or null when complete.
    pub next_cursor: Option<String>,
}

/// Connection counts for one catalog app.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AppConnectionsSummary {
    /// Stable app identifier.
    pub app_id: String,
    /// Usable connections.
    pub active: u64,
    /// Connections requiring new consent.
    pub needs_reauth: u64,
}

/// Counts for a customer and each app with connections.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionsSummary {
    /// Distinct users with at least one connection.
    pub users: u64,
    /// Total connections.
    pub connections: u64,
    /// Connections requiring new consent.
    pub needs_reauth: u64,
    /// Counts by app; apps with no connections are omitted.
    pub apps: Vec<AppConnectionsSummary>,
}

/// Current usability of a connection.
#[derive(
    Clone, Copy, Debug, Deserialize, Serialize, ToSchema, strum::EnumString, strum::Display,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ConnectionStatus {
    /// Grant is available.
    Active,
    /// User must grant access again.
    NeedsReauth,
}

/// Result of deleting a connection.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeleteResponse {
    /// True when the vendor confirmed revoking the grant. False when it has no
    /// revocation endpoint, the revocation failed, or another of the user's live
    /// connections shares the grant. The local delete happened either way.
    pub vendor_grant_revoked: bool,
}

/// An exported OAuth access token.
#[derive(Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TokenResponse {
    /// Bearer token for the vendor API.
    pub access_token: String,
    /// Expiration, when supplied by the vendor.
    pub expires_at: Option<DateTime<Utc>>,
}

impl std::fmt::Debug for TokenResponse {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TokenResponse")
            .field("access_token", &"[REDACTED]")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

impl Drop for TokenResponse {
    fn drop(&mut self) {
        self.access_token.zeroize();
    }
}

/// Connect API error body.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct ErrorResponse {
    /// Stable machine-readable error code.
    pub error: String,
}

/// MCP gateway error body.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct McpErrorResponse {
    /// Stable machine-readable error code.
    pub error: String,
    /// App for which the request failed.
    pub app_id: String,
}

/// Whether a customer may use the API.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CustomerStatus {
    /// Keys work.
    Active,
    /// Every key is refused with `customer_suspended`.
    Suspended,
}

impl CustomerStatus {
    /// The value used on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Suspended => "suspended",
        }
    }
}

/// A customer's own account.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
pub struct Account {
    /// Customer identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Whether the customer may use the API.
    pub status: CustomerStatus,
    /// Origins a connect session may return the user to.
    pub redirect_origins: Vec<String>,
    /// Where the account's owner is reached, when set.
    pub billing_email: Option<String>,
    /// Creation time.
    pub created_at: DateTime<Utc>,
    /// The customer signed itself up. It registers its own OAuth client
    /// (`/v1/account/clients/{app_id}`) for any app Connect would otherwise
    /// reach through one of its own OAuth apps.
    #[serde(default)]
    pub self_serve: bool,
    /// The account's email is proven. A self-serve account proves it by
    /// following the link mailed to it; until then its key gets 403
    /// `email_unverified` on connect sessions, token exports, and the MCP
    /// gateway. Accounts Connect's operator made are always proven.
    #[serde(default = "proven")]
    pub email_verified: bool,
}

fn proven() -> bool {
    true
}

/// Distinguishes a field left out of a PATCH from one sent as `null`.
fn nullable<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Changes to a customer's own account. A field left out stays as it is.
#[derive(Clone, Debug, Default, Deserialize, Serialize, ToSchema)]
pub struct UpdateAccountRequest {
    /// New display name; not empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Replaces the redirect origins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect_origins: Option<Vec<String>>,
    /// New account email; `Some(None)`, sent as `null`, clears it.
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(value_type = Option<String>)]
    pub billing_email: Option<Option<String>>,
}

/// A customer API key, without its secret.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
pub struct ApiKey {
    /// Key identifier.
    pub id: String,
    /// The customer's label for the key.
    pub name: Option<String>,
    /// First characters of the key, enough to recognize it.
    pub prefix: String,
    /// Creation time.
    pub created_at: DateTime<Utc>,
    /// Last authenticated request, to the minute.
    pub last_used_at: Option<DateTime<Utc>>,
    /// When the key was revoked; null while it works.
    pub revoked_at: Option<DateTime<Utc>>,
    /// True for the key that made this request. Always false for an operator.
    pub current: bool,
}

/// Body for creating an API key.
#[derive(Clone, Debug, Default, Deserialize, Serialize, ToSchema)]
pub struct CreateKeyRequest {
    /// A label for the key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A new API key and its secret, which is shown this once.
#[derive(Clone, Deserialize, Serialize, ToSchema)]
pub struct CreatedApiKey {
    /// The key's record.
    pub key: ApiKey,
    /// The full key to authenticate with. Connect keeps only its hash.
    pub secret: String,
}

impl std::fmt::Debug for CreatedApiKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CreatedApiKey")
            .field("key", &self.key)
            .field("secret", &"[REDACTED]")
            .finish()
    }
}

/// Successful requests by kind: `mcp_request`, `token_export`,
/// `connect_session`, and `api_request`. A kind with none is left out.
pub type UsageTotals = std::collections::BTreeMap<String, u64>;

/// One key's requests in a period.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
pub struct KeyUsage {
    /// Key identifier.
    pub key_id: String,
    /// First characters of the key.
    pub prefix: String,
    /// The customer's label for the key.
    pub name: Option<String>,
    /// Requests by kind.
    pub totals: UsageTotals,
}

/// One UTC day's requests.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
pub struct DayUsage {
    /// The day.
    pub day: NaiveDate,
    /// Requests by kind.
    pub totals: UsageTotals,
}

/// A customer's usage in one UTC calendar month.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
pub struct Usage {
    /// The month, `YYYY-MM`.
    pub period: String,
    /// First instant of the month.
    pub period_start: DateTime<Utc>,
    /// First instant of the next month.
    pub period_end: DateTime<Utc>,
    /// Distinct users seen in the month.
    pub active_users: u64,
    /// Requests by kind.
    pub totals: UsageTotals,
    /// Requests by key; keys with none are left out.
    pub keys: Vec<KeyUsage>,
    /// Requests by day, oldest first; days with none are left out.
    pub days: Vec<DayUsage>,
}

/// Body for signing a company up.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct SignupRequest {
    /// Where the account's owner is reached. The only required field.
    pub email: String,
    /// The account's display name; the email address when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Origins a connect session may return the user to. None are needed
    /// until a session names a `redirect_url`; set them then with
    /// `PATCH /v1/account`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub redirect_origins: Vec<String>,
}

/// A company that just signed up, and its first key's secret, which is shown
/// this once.
#[derive(Clone, Deserialize, Serialize, ToSchema)]
pub struct SignedUp {
    /// The new account.
    pub account: Account,
    /// The first key's record.
    pub key: ApiKey,
    /// The full key to authenticate with. Connect keeps only its hash.
    pub secret: String,
}

impl std::fmt::Debug for SignedUp {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SignedUp")
            .field("account", &self.account)
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

/// Body for registering the customer's own OAuth client for an app.
#[derive(Clone, Deserialize, Serialize, ToSchema)]
pub struct SetCustomerClientRequest {
    /// The client id the vendor issued to the customer's OAuth app.
    pub client_id: String,
    /// Its secret. Connect stores it encrypted and never returns it.
    pub client_secret: String,
}

impl std::fmt::Debug for SetCustomerClientRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SetCustomerClientRequest")
            .field("client_id", &self.client_id)
            .finish_non_exhaustive()
    }
}

/// The customer's own OAuth client for one app. New consents by the
/// customer's users go through it instead of Connect's client.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
pub struct CustomerClient {
    /// The app the client is for.
    pub app_id: String,
    /// The client id at the vendor.
    pub client_id: String,
    /// The redirect URI to register on the vendor's app.
    pub redirect_uri: String,
    /// When it was registered with Connect.
    pub created_at: DateTime<Utc>,
}

/// A customer's running month, in short.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
pub struct CurrentPeriod {
    /// The month, `YYYY-MM`.
    pub period: String,
    /// Distinct users seen so far.
    pub active_users: u64,
    /// Successful requests so far, every kind.
    pub requests: u64,
}

/// A customer as Connect's operator sees it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
pub struct OperatorCustomer {
    /// The customer's account.
    #[serde(flatten)]
    pub account: Account,
    /// Keys that are not revoked.
    pub active_keys: u32,
    /// The running month.
    pub current_period: CurrentPeriod,
}

/// A customer and its keys, as Connect's operator sees them.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
pub struct OperatorCustomerDetail {
    /// The customer.
    #[serde(flatten)]
    pub customer: OperatorCustomer,
    /// Every key, newest first, revoked ones included.
    pub keys: Vec<ApiKey>,
}

/// Operator's body for creating a customer.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct CreateCustomerRequest {
    /// Display name; not empty.
    pub name: String,
    /// Origins a connect session may return the user to.
    pub redirect_origins: Vec<String>,
    /// Where the account's owner is reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub billing_email: Option<String>,
}

/// A new customer and its first key's secret, which is shown this once.
#[derive(Clone, Deserialize, Serialize, ToSchema)]
pub struct CreatedCustomer {
    /// The customer, with its first key.
    pub customer: OperatorCustomerDetail,
    /// The full key to authenticate with. Connect keeps only its hash.
    pub secret: String,
}

impl std::fmt::Debug for CreatedCustomer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CreatedCustomer")
            .field("customer", &self.customer)
            .field("secret", &"[REDACTED]")
            .finish()
    }
}

/// Operator's changes to a customer. A field left out stays as it is.
#[derive(Clone, Debug, Default, Deserialize, Serialize, ToSchema)]
pub struct UpdateCustomerRequest {
    /// New display name; not empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Replaces the redirect origins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect_origins: Option<Vec<String>>,
    /// New account email; `Some(None)`, sent as `null`, clears it.
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(value_type = Option<String>)]
    pub billing_email: Option<Option<String>>,
    /// Suspends or reactivates the customer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<CustomerStatus>,
    /// False lets a customer that signed itself up use Connect's own OAuth
    /// apps; true takes that away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub self_serve: Option<bool>,
}
