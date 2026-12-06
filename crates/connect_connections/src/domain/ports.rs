//! The connections context's ports: its repository, the grant cipher, and
//! what it needs of customer accounts.

use uuid::Uuid;

use connect_core::domain::{Error, Grant};

use super::models::{
    Connection, ConnectionPosition, ConnectionStatus, ConnectionsSummary, Envelope,
    ListedConnection, ListedUser, UserPosition,
};

/// Seals and opens grants, bound to their customer and connection, so a
/// copied row doesn't open.
// `async_trait`, not a native async trait: services hold this port as
// `Arc<dyn ..>`, which needs an object-safe trait.
#[async_trait::async_trait]
pub trait GrantCipher: Send + Sync {
    /// Seals `grant` for `connection_id` (or another encryption context).
    async fn seal(
        &self,
        customer_id: Uuid,
        connection_id: Uuid,
        grant: &Grant,
    ) -> Result<Envelope, Error>;
    /// Opens what [`Self::seal`] sealed for the same customer and context.
    async fn open(
        &self,
        customer_id: Uuid,
        connection_id: Uuid,
        envelope: &Envelope,
    ) -> Result<Grant, Error>;
}

/// A customer's connections and users, as stored.
// `async_trait`, not a native async trait: services hold this port as
// `Arc<dyn ..>`, which needs an object-safe trait.
#[async_trait::async_trait]
pub trait Repository: Send + Sync {
    /// The user's connections, hidden `<app>:api` rows left out.
    async fn list(&self, customer_id: Uuid, user_id: &str) -> Result<Vec<Connection>, Error>;
    /// Up to `limit` of the customer's connections after `position`, newest
    /// first.
    async fn list_customer_connections(
        &self,
        customer_id: Uuid,
        limit: i64,
        position: Option<ConnectionPosition>,
        app_id: Option<&str>,
        status: Option<ConnectionStatus>,
    ) -> Result<Vec<ListedConnection>, Error>;
    /// Up to `limit` of the customer's users after `position`, with their
    /// connections.
    async fn list_users(
        &self,
        customer_id: Uuid,
        limit: i64,
        position: Option<UserPosition>,
        app_id: Option<&str>,
        status: Option<ConnectionStatus>,
    ) -> Result<Vec<ListedUser>, Error>;
    /// Counts of the customer's users and connections.
    async fn connections_summary(&self, customer_id: Uuid) -> Result<ConnectionsSummary, Error>;
}

/// What connections need of customer accounts.
// `async_trait`, not a native async trait: services hold this port as
// `Arc<dyn ..>`, which needs an object-safe trait.
#[async_trait::async_trait]
pub trait Customers: Send + Sync {
    /// Counts `user_id` as active this month.
    async fn record_active_user(&self, customer_id: Uuid, user_id: &str) -> Result<(), Error>;
}
