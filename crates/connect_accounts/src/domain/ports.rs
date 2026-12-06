//! What accounts need from outside: storage and mail. Each is an
//! `Arc<dyn ...>` the composition root picks, so the traits stay object safe
//! with `#[async_trait]` (CS-60).

use chrono::{DateTime, Utc};
use uuid::Uuid;

use connect_core::domain::{CustomerApiKey, Error};

use super::models::{
    ApiKey, AuthenticatedKey, Customer, CustomerChanges, NewCustomer, Period, UsageKind, UsageRow,
};

/// Where customers, keys, usage and verification links are kept:
/// `connect_store`'s Postgres in a deployment.
#[async_trait::async_trait]
pub trait AccountRepository: Send + Sync {
    /// The key's owner, whether or not the customer is suspended.
    async fn authenticate_key(&self, key: &str) -> Result<AuthenticatedKey, Error>;
    /// Counts one successful request against the key today, and the user, if
    /// the request had one, as active this month.
    async fn record_usage(
        &self,
        customer_id: Uuid,
        key_id: Uuid,
        kind: UsageKind,
        user_id: Option<&str>,
    ) -> Result<(), Error>;
    /// Counts the user as active this month for the customer.
    async fn record_active_user(&self, customer_id: Uuid, user_id: &str) -> Result<(), Error>;
    /// One customer or all of them by creation time, counted over `period`.
    async fn customers(&self, id: Option<Uuid>, period: Period) -> Result<Vec<Customer>, Error>;
    /// How many customers have signed themselves up since `since`.
    async fn signups_since(&self, since: DateTime<Utc>) -> Result<u64, Error>;
    /// How many customers signed themselves up with `email` as their account
    /// email since `since`, ignoring letter case.
    async fn signups_by_email_since(&self, email: &str, since: DateTime<Utc>)
    -> Result<u64, Error>;
    /// Makes the customer and its first key, and returns its id and the
    /// key's secret.
    async fn create_account(&self, customer: &NewCustomer)
    -> Result<(Uuid, CustomerApiKey), Error>;
    /// False when there is no such customer.
    async fn update_customer(&self, id: Uuid, changes: &CustomerChanges) -> Result<bool, Error>;
    /// Newest first, revoked ones included.
    async fn keys(&self, customer_id: Uuid) -> Result<Vec<ApiKey>, Error>;
    /// A new key for the customer, with its secret.
    async fn create_key(
        &self,
        customer_id: Uuid,
        name: Option<&str>,
    ) -> Result<(ApiKey, CustomerApiKey), Error>;
    /// Revokes the customer's key. With `keep_last`, refuses to revoke the
    /// only active one.
    async fn revoke_key(
        &self,
        customer_id: Uuid,
        key_id: Uuid,
        keep_last: bool,
    ) -> Result<ApiKey, Error>;
    /// The customer's daily counts per key and kind over `period`, by day.
    async fn usage(&self, customer_id: Uuid, period: Period) -> Result<Vec<UsageRow>, Error>;
    /// Keeps an emailed verification link for `email`, by its token's SHA-256.
    async fn create_email_verification(
        &self,
        customer_id: Uuid,
        email: &str,
        token_hash: &[u8; 32],
        expires_at: DateTime<Utc>,
    ) -> Result<(), Error>;
    /// How many verification links the customer was sent since `since`.
    async fn email_verifications_since(
        &self,
        customer_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<u64, Error>;
    /// Uses a verification link: once, before it expires, and only while it
    /// names the customer's current account email (letter case aside). Then
    /// the customer's email is proven and its id returned; otherwise `None`.
    async fn verify_email(&self, token_hash: &[u8; 32]) -> Result<Option<Uuid>, Error>;
}

/// Delivers the link a self-serve customer proves its account email with.
#[async_trait::async_trait]
pub trait Mailer: Send + Sync {
    /// Mails `link`, which proves `to` is the customer's when followed.
    async fn deliver_verification(
        &self,
        to: &str,
        link: &str,
    ) -> Result<(), connect_core::domain::MailError>;
}
