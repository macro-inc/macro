use async_trait::async_trait;
use granola_sync_core::{
    models::GRANOLA_APP,
    ports::{Accounts, Result},
};
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;
use {integrations_core::models::ConnectorId, integrations_core::service::ApiConnectionsService};

#[cfg(test)]
mod test;

/// Whose Granola sync may run, as the connectors services decide it.
///
/// Sync reads Granola's REST API, so it follows only connections that give
/// API access. A Granola connection held through a source that provides
/// tools only (the vendor's MCP server) gives none, so it is not
/// synced.
pub struct ConnectedAccounts<S>(pub Arc<S>);

/// Granola's catalog app.
pub(crate) fn granola() -> Result<ConnectorId> {
    Ok(ConnectorId::parse(GRANOLA_APP)?)
}

/// Who the sync's calls are audited as made by: the Granola sync.
pub(crate) fn sync() -> Result<integrations_core::served::Actor> {
    Ok(integrations_core::served::Actor::Sync {
        integration: granola()?,
    })
}

#[async_trait]
impl<S: ApiConnectionsService> Accounts for ConnectedAccounts<S> {
    async fn connected(&self, user: &MacroUserIdStr<'static>) -> Result<bool> {
        Ok(self
            .0
            .connection(user, &granola()?, sync()?)
            .await?
            .is_some())
    }

    async fn holders(&self) -> Result<Vec<MacroUserIdStr<'static>>> {
        Ok(self
            .0
            .holders(&granola()?, sync()?)
            .await?
            .into_iter()
            .map(|handle| handle.user().clone())
            .collect())
    }
}
