//! What `/admin` needs from outside: its store and its mail.

use async_trait::async_trait;

use super::models::{AppCounts, CustomerCounts, CustomerMonth, NewSession, Totals, UserRow};
use connect_core::domain::{Error, MailError};

/// Sign-in state, and read-only counts across all customers.
/// `#[async_trait]` because it's used as `Arc<dyn AdminStore>`.
#[async_trait]
pub trait AdminStore: Send + Sync {
    /// Records one hit and returns the bucket's hits inside the window, this
    /// one included.
    async fn hit_throttle(&self, bucket: &str, window_secs: f64) -> Result<i64, Error>;
    /// Makes this the address's only usable code.
    async fn replace_code(
        &self,
        email: &str,
        salt: &[u8],
        code_hash: &[u8],
        lifetime_secs: f64,
    ) -> Result<(), Error>;
    /// Spends one attempt on the address's live code and, if `matches` accepts
    /// it, consumes the code and creates the session. `matches` receives the
    /// salt and the stored hash.
    async fn consume_code(
        &self,
        email: &str,
        max_attempts: i32,
        matches: &(dyn for<'a, 'b> Fn(&'a [u8], &'b [u8]) -> bool + Send + Sync),
        session: NewSession<'_>,
    ) -> Result<bool, Error>;
    /// The signed-in address, if the session exists and hasn't expired.
    async fn session_email(&self, token_hash: &[u8]) -> Result<Option<String>, Error>;
    /// Ends the session, if it exists.
    async fn delete_session(&self, token_hash: &[u8]) -> Result<(), Error>;
    /// Totals across every customer.
    async fn totals(&self) -> Result<Totals, Error>;
    /// Connections per connection row id, by status.
    async fn app_counts(&self) -> Result<Vec<AppCounts>, Error>;
    /// Users and connections per customer.
    async fn customer_counts(&self) -> Result<Vec<CustomerCounts>, Error>;
    /// The running UTC month's counts per customer. Counts keys without
    /// reading them.
    async fn customer_month(&self) -> Result<Vec<CustomerMonth>, Error>;
    /// Up to `limit` connections from `offset`, newest first, filtered by
    /// app row id, status, and a case-insensitive substring of the external
    /// user id, each when given.
    async fn users(
        &self,
        app_id: Option<&str>,
        status: Option<&str>,
        user: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<UserRow>, Error>;
}

/// Delivers `/admin` sign-in codes. `#[async_trait]` because it's used as
/// `Arc<dyn Mailer>`.
#[async_trait]
pub trait Mailer: Send + Sync {
    /// Mails `code`, the sign-in code for `to`.
    async fn deliver_code(&self, to: &str, code: &str) -> Result<(), MailError>;
}
