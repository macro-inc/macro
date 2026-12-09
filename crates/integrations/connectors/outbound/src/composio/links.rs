//! The connect links users started, in Redis under the user and app, for as
//! long as a link can be used: completing accepts only the account that
//! user's latest link made, never an older one Composio still lists.

use crate::composio::models::ListedAccount;
use chrono::{DateTime, Utc};
use connectors_core::models::ConnectorId;
use macro_user_id::user_id::MacroUserIdStr;
use redis::AsyncCommands as _;
use rootcause::Report;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const KEY_PREFIX: &str = "connectors:composio_link:";
/// How long a started link waits to be completed: longer than Composio keeps
/// a link usable.
const TTL_SECONDS: u64 = 3600;
/// How far Composio's clock may run behind Macro's when completing a link
/// Composio named no account for: an account made this long before the
/// link was asked for still counts as the link's.
const CLOCK_SKEW: chrono::TimeDelta = chrono::TimeDelta::seconds(30);

/// One started link: the account Composio made for it, when it says, and
/// when it was started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StartedLink {
    /// The connected account the link connects (`ca_...`), if Composio
    /// named it.
    pub(crate) account: Option<String>,
    /// When Macro asked for the link.
    pub(crate) started_at: DateTime<Utc>,
}

impl StartedLink {
    /// Whether this link made `account`: the account Composio named for it,
    /// or, when it named none, any made since the link was asked for.
    pub(crate) fn made(&self, account: &ListedAccount) -> bool {
        match &self.account {
            Some(id) => account.id == *id,
            None => account.created_at >= self.started_at - CLOCK_SKEW,
        }
    }
}

/// Where started links wait.
///
/// `#[async_trait]`: the source holds it as `Arc<dyn ComposioLinks>`, so
/// tests swap in memory.
#[async_trait::async_trait]
pub(crate) trait ComposioLinks: Send + Sync {
    /// Keep `link` as `user`'s latest for `app`, replacing any before it.
    async fn save(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        link: &StartedLink,
    ) -> Result<(), Report>;
    /// `user`'s latest link for `app`, left in place: the app polls.
    async fn latest(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<StartedLink>, Report>;
}

/// [`ComposioLinks`] in Redis.
pub(crate) struct RedisLinks {
    client: Arc<redis::Client>,
}

impl RedisLinks {
    pub(crate) fn new(client: Arc<redis::Client>) -> Self {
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

fn key(user: &MacroUserIdStr<'static>, app: &ConnectorId) -> String {
    format!("{KEY_PREFIX}{}:{}", user.as_ref(), app.as_str())
}

#[async_trait::async_trait]
impl ComposioLinks for RedisLinks {
    #[tracing::instrument(name = "composio.link_save", skip_all, fields(app = %app), err)]
    async fn save(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        link: &StartedLink,
    ) -> Result<(), Report> {
        let value = serde_json::to_string(link).map_err(Report::new)?;
        self.connection()
            .await?
            .set_ex::<_, _, ()>(key(user, app), value, TTL_SECONDS)
            .await
            .map_err(Report::new)?;
        Ok(())
    }

    #[tracing::instrument(name = "composio.link_latest", skip_all, fields(app = %app), err)]
    async fn latest(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<StartedLink>, Report> {
        let value: Option<String> = self
            .connection()
            .await?
            .get(key(user, app))
            .await
            .map_err(Report::new)?;
        value
            .map(|value| serde_json::from_str(&value))
            .transpose()
            .map_err(|error| Report::new(error).into_dynamic())
    }
}
