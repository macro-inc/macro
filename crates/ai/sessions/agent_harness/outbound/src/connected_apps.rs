//! Whether a user has an app connected, as the connectors service decides
//! it: the same answer chat tool loading and the sandbox get.

use std::sync::Arc;

use macro_user_id::user_id::MacroUserIdStr;
use {
    integrations_core::models::ConnectorId, integrations_core::models::ConnectorKey,
    integrations_core::models::ConnectorsError, integrations_core::served::Actor,
    integrations_core::service::McpConnectionsService,
};

use agent_harness_core::app_connections::ConnectedApps;

#[cfg(test)]
mod test;

/// The user's connections could not be read.
#[derive(Debug, thiserror::Error)]
#[error("could not read the app connection: {0}")]
pub struct ConnectionLookupError(#[from] ConnectorsError);

/// [`ConnectedApps`] over the connectors service.
pub struct ConnectorsConnectedApps<Connections> {
    connections: Arc<Connections>,
}

impl<Connections> ConnectorsConnectedApps<Connections> {
    /// Answer from `connections`.
    pub fn new(connections: Arc<Connections>) -> Self {
        Self { connections }
    }
}

impl<Connections> ConnectedApps for ConnectorsConnectedApps<Connections>
where
    Connections: McpConnectionsService,
{
    type Err = ConnectionLookupError;

    #[tracing::instrument(skip(self, user), err)]
    async fn connected_app_name(
        &self,
        user: &MacroUserIdStr<'static>,
        app_slug: &str,
    ) -> Result<Option<String>, ConnectionLookupError> {
        // A string that is not an app slug names no app anyone connected.
        let Ok(app) = ConnectorId::from_legacy(app_slug) else {
            return Ok(None);
        };
        let key = ConnectorKey::App(app);
        let connections = self.connections.connections(user, Actor::User).await?;

        Ok(connections.connected_name(&key).map(str::to_owned))
    }
}
