//! The ports one Connect context calls another through.

use uuid::Uuid;
use zeroize::Zeroizing;

use super::{Error, Grant};

/// The bot Connect's own Slack app has in the workspace a user connected:
/// what publishes their App Home. Slack gives one bot token per workspace;
/// each connection keeps the copy its own consent returned.
pub struct SlackBot {
    /// The connection whose consent returned it.
    pub connection_id: Uuid,
    /// Slack's workspace id, `T...`.
    pub team_id: String,
    /// The connecting user's Slack id, `U...`: whose App Home it is.
    pub slack_user_id: String,
    /// The bot token, `xoxb-...`. Never logged, never shown.
    pub token: Zeroizing<String>,
}

/// Told when a Slack connection with a bot starts or ends, to keep the user's
/// App Home in Slack true. A failed publish never fails a connect or a
/// disconnect.
// `async_trait`: held as `Arc<dyn ...>`, so it must be object safe.
#[async_trait::async_trait]
pub trait SlackHome: Send + Sync {
    /// A user's Slack consent came back with a bot, now stored. Returns at
    /// once; the publish runs in the background.
    fn connected(&self, customer_id: Uuid, user_id: String);
    /// A user's Slack connection is about to be deleted; `bot` is what it
    /// has. Awaited, bounded by [`SLACK_HOME_BUDGET`], before the delete: the
    /// privacy policy lets Connect use a token only while its connection
    /// exists, so the bot's last publish happens here, never after.
    async fn disconnecting(&self, customer_id: Uuid, bot: &SlackBot);
}

/// The longest a disconnect waits on the user's Slack Home.
pub const SLACK_HOME_BUDGET: std::time::Duration = std::time::Duration::from_secs(5);

/// Where Homes get a user's Slack bot, and drop one Slack says is dead.
// `async_trait`: held as `Arc<dyn ...>`, so it must be object safe.
#[async_trait::async_trait]
pub trait SlackBots: Send + Sync {
    /// The user's Slack bot, if their Slack connection has one.
    async fn slack_bot(&self, customer_id: Uuid, user_id: &str) -> Result<Option<SlackBot>, Error>;
    /// Drops a bot Slack says is gone.
    async fn forget_slack_bot(&self, connection_id: Uuid) -> Result<(), Error>;
}

/// What the MCP surfaces (the gateway and the API connectors) need of
/// connections: the user's grant for an app, and what happened with it.
// `async_trait`: held as `Arc<dyn ...>`, so it must be object safe.
#[async_trait::async_trait]
pub trait Grants: Send + Sync {
    /// The vendor MCP server's URL for the user's connection to `app_id`.
    async fn mcp_url(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<String, Error>;
    /// The grant the gateway sends to the vendor's MCP server.
    async fn mcp_grant(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Grant, Error>;
    /// The grant a token export or an API connector uses: the API's, where
    /// the app has one.
    async fn export(&self, customer_id: Uuid, user_id: &str, app_id: &str) -> Result<Grant, Error>;
    /// After the vendor refused `rejected_access_token` with a 401: a fresh
    /// grant to retry with, or `None` when there is none to try.
    async fn recover_vendor_unauthorized(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        rejected_access_token: &str,
        can_retry: bool,
        already_retried: bool,
    ) -> Result<Option<Grant>, Error>;
    /// Records an agent's tool call for the connect funnel.
    async fn record_tool_call(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        tool: &str,
        ok: bool,
    );
}

/// What a Slack Home's disconnect page needs of connections.
// `async_trait`: held as `Arc<dyn ...>`, so it must be object safe.
#[async_trait::async_trait]
pub trait Disconnects: Send + Sync {
    /// Disconnects the user from `app_id` as deleting the connection through
    /// the API does, the vendor's revoke included. `false`: there was no
    /// such connection.
    async fn disconnect(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<bool, Error>;
}
