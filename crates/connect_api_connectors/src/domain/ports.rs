//! What the Slack Homes need from outside: their store.

use connect_core::domain::Error;
use uuid::Uuid;

use super::models::{HomeState, LinkedConnection};

/// Where Homes keep agents' tool calls and their disconnect links.
#[async_trait::async_trait]
pub trait SlackHomeStore: Send + Sync {
    /// Records a tool call on the user's connection to `app_id`, and keeps
    /// only the newest [`super::models::KEPT_CALLS`]. No connection, nothing recorded.
    async fn record_call(
        &self,
        customer_id: Uuid,
        external_user_id: &str,
        app_id: &str,
        tool: &str,
        ok: bool,
    ) -> Result<(), Error>;
    /// The user's Slack connection and its newest tool calls.
    async fn home_state(
        &self,
        customer_id: Uuid,
        external_user_id: &str,
    ) -> Result<Option<HomeState>, Error>;
    /// A customer's name, which outlives its users' connections.
    async fn customer_name(&self, customer_id: Uuid) -> Result<Option<String>, Error>;
    /// Makes `link_hash` the connection's only disconnect link.
    async fn set_link(&self, connection_id: Uuid, link_hash: &[u8; 32]) -> Result<(), Error>;
    /// The Slack connection whose current disconnect link hashes to `link_hash`.
    async fn linked_connection(
        &self,
        link_hash: &[u8; 32],
    ) -> Result<Option<LinkedConnection>, Error>;
}
