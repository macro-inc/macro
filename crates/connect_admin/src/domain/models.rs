//! What `/admin` reads: sign-in state and counts across all customers.

use chrono::{DateTime, Utc};

/// A session to create when a code is accepted.
pub struct NewSession<'a> {
    pub token_hash: &'a [u8],
    pub lifetime_secs: f64,
}

pub struct Totals {
    pub customers: i64,
    pub users: i64,
    pub connections: i64,
    pub needs_reauth: i64,
}

pub struct AppCounts {
    pub app_id: String,
    pub active: i64,
    pub needs_reauth: i64,
}

pub struct CustomerCounts {
    pub name: String,
    pub users: i64,
    pub connections: i64,
}

pub struct UserRow {
    pub customer: String,
    pub external_user_id: String,
    pub app_id: String,
    pub status: String,
    /// Why it needs re-auth, when Connect knows.
    pub reauth_reason: Option<String>,
    pub connected_at: DateTime<Utc>,
    pub token_expires_at: Option<DateTime<Utc>>,
}

/// A customer's counts for the running UTC month.
pub struct CustomerMonth {
    pub name: String,
    pub status: String,
    pub active_keys: i64,
    pub active_users: i64,
    pub requests: i64,
}
