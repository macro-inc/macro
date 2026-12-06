//! What `/admin` reads: sign-in state and counts across all customers.

use chrono::{DateTime, Utc};

/// A session to create when a code is accepted.
pub struct NewSession<'a> {
    /// SHA-256 of the session token; the token itself is never stored.
    pub token_hash: &'a [u8],
    /// How long the session lives.
    pub lifetime_secs: f64,
}

/// Totals across every customer.
pub struct Totals {
    /// Customers.
    pub customers: i64,
    /// Distinct (customer, external user) pairs with a connection.
    pub users: i64,
    /// Connections.
    pub connections: i64,
    /// Connections that need re-auth.
    pub needs_reauth: i64,
}

/// One connection row id's connections (`<app>`, or `<app>:api` for its API
/// grant), by status.
pub struct AppCounts {
    /// The connection row's app id.
    pub app_id: String,
    /// Active connections.
    pub active: i64,
    /// Connections that need re-auth.
    pub needs_reauth: i64,
}

/// One customer's users and connections.
pub struct CustomerCounts {
    /// The customer's name.
    pub name: String,
    /// Distinct external users with a connection.
    pub users: i64,
    /// Connections.
    pub connections: i64,
}

/// One connection, as the connections table lists it. No token, secret or
/// ciphertext.
pub struct UserRow {
    /// The customer's name.
    pub customer: String,
    /// The customer's id for its user.
    pub external_user_id: String,
    /// The connection row's app id.
    pub app_id: String,
    /// The connection's status (`active`, `needs_reauth`, ...).
    pub status: String,
    /// Why it needs re-auth, when Connect knows.
    pub reauth_reason: Option<String>,
    /// When the user connected.
    pub connected_at: DateTime<Utc>,
    /// When the stored access token expires, if it does.
    pub token_expires_at: Option<DateTime<Utc>>,
}

/// A customer's counts for the running UTC month.
pub struct CustomerMonth {
    /// The customer's name.
    pub name: String,
    /// The customer's status (`active`, `suspended`, ...).
    pub status: String,
    /// API keys not revoked.
    pub active_keys: i64,
    /// Users recorded this month.
    pub active_users: i64,
    /// Requests this month.
    pub requests: i64,
}
