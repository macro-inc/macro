//! Connect flows waiting for their redirect, in Redis under their `state`,
//! for as long as the connector keeps an authorization request alive.

use connector_client::Secret;
use macro_user_id::user_id::MacroUserIdStr;
use redis::AsyncCommands as _;
use rootcause::Report;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const KEY_PREFIX: &str = "connectors:connector_flow:";
/// How long a flow waits for its redirect.
const TTL_SECONDS: u64 = 600;

/// One flow: whose, for which app, through which provider, and its PKCE
/// verifier (sent only with the code).
#[derive(Serialize, Deserialize)]
pub struct Flow {
    /// The account the connection is for, as stored.
    pub user: String,
    pub app: String,
    pub provider: String,
    pub verifier: String,
    /// The grant a reconnect asked the connector to replace, if any.
    #[serde(default)]
    pub replacing: Option<String>,
}

impl Flow {
    /// The account the connection is for.
    pub fn user(&self) -> Result<MacroUserIdStr<'static>, Report> {
        integrations_outbound::parse_user(&self.user)
    }
}

impl std::fmt::Debug for Flow {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Flow")
            .field("app", &self.app)
            .field("provider", &self.provider)
            .finish_non_exhaustive()
    }
}

/// Where flows wait.
///
/// `#[async_trait]`: the source holds it as `Arc<dyn Flows>`, so tests swap
/// in memory.
#[async_trait::async_trait]
pub trait Flows: Send + Sync {
    /// Keep `flow` under `state`.
    async fn save(&self, state: &Secret, flow: &Flow) -> Result<(), Report>;
    /// The flow under `state`, left in place.
    async fn peek(&self, state: &str) -> Result<Option<Flow>, Report>;
    /// The flow under `state`, removed: a redirect is redeemed once.
    async fn take(&self, state: &str) -> Result<Option<Flow>, Report>;
}

/// [`Flows`] in Redis.
pub struct RedisFlows {
    client: Arc<redis::Client>,
}

impl RedisFlows {
    /// Flows kept in `client`'s Redis.
    pub fn new(client: Arc<redis::Client>) -> Self {
        Self { client }
    }

    async fn connection(&self) -> Result<redis::aio::MultiplexedConnection, Report> {
        self.client
            .get_multiplexed_async_connection()
            .await
            .map_err(Report::new)
            .map_err(Report::into_dynamic)
    }
}

fn decode(value: Option<String>) -> Result<Option<Flow>, Report> {
    value
        .map(|value| serde_json::from_str(&value))
        .transpose()
        .map_err(|error| Report::new(error).into_dynamic())
}

#[async_trait::async_trait]
impl Flows for RedisFlows {
    #[tracing::instrument(name = "connector.flow_save", skip_all, err)]
    async fn save(&self, state: &Secret, flow: &Flow) -> Result<(), Report> {
        let value = serde_json::to_string(flow).map_err(Report::new)?;
        self.connection()
            .await?
            .set_ex::<_, _, ()>(
                format!("{KEY_PREFIX}{}", state.expose()),
                value,
                TTL_SECONDS,
            )
            .await
            .map_err(Report::new)?;
        Ok(())
    }

    #[tracing::instrument(name = "connector.flow_peek", skip_all, err)]
    async fn peek(&self, state: &str) -> Result<Option<Flow>, Report> {
        let value: Option<String> = self
            .connection()
            .await?
            .get(format!("{KEY_PREFIX}{state}"))
            .await
            .map_err(Report::new)?;
        decode(value)
    }

    #[tracing::instrument(name = "connector.flow_take", skip_all, err)]
    async fn take(&self, state: &str) -> Result<Option<Flow>, Report> {
        let value: Option<String> = self
            .connection()
            .await?
            .get_del(format!("{KEY_PREFIX}{state}"))
            .await
            .map_err(Report::new)?;
        decode(value)
    }
}
