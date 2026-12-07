//! `Connections`: seeing and removing connections.
//!
//! Disconnect revokes the grant at the provider where its spec can (with
//! the client that issued it), then deletes the row whatever the provider
//! said, and tells Macro.

use async_trait::async_trait;
use tracing::Instrument;

use super::ConnectorService;
use crate::conventions::with_issuing_client;
use crate::model::{Connection, ConnectionId, Event, MacroUserId, Result, StoredConnection};
use crate::ports::inbound::Connections;

#[async_trait]
impl Connections for ConnectorService {
    async fn list(&self, user: &MacroUserId) -> Result<Vec<Connection>> {
        self.ports.connections.list(user).await
    }

    async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> Result<Connection> {
        Ok(self.ports.connections.get(user, id).await?.connection)
    }

    async fn disconnect(&self, user: &MacroUserId, id: &ConnectionId) -> Result<()> {
        let span = tracing::info_span!(
            "connector.disconnect",
            connection = %id.0,
            provider = tracing::field::Empty,
            revoked = tracing::field::Empty,
        );
        async {
            let row = self.ports.connections.get(user, id).await?;
            tracing::Span::current().record("provider", row.connection.provider.0.as_str());
            let revoked = self.revoke_upstream(&row).await;
            tracing::Span::current().record("revoked", revoked);
            self.ports.connections.delete(user, id).await?;
            self.ports
                .events
                .publish(Event::Disconnected {
                    user: user.clone(),
                    connection: id.clone(),
                })
                .await;
            Ok(())
        }
        .instrument(span)
        .await
    }
}

impl ConnectorService {
    /// Ends the grant at the provider, best effort: a provider that can't
    /// revoke, is down, or refuses doesn't stop the delete. Whether it was
    /// revoked.
    async fn revoke_upstream(&self, row: &StoredConnection) -> bool {
        let config = with_issuing_client(&row.config, row.client.as_ref());
        let spec = match self.catalog.get(&row.connection.provider, &config).await {
            Ok(spec) => spec,
            Err(e) => {
                tracing::warn!(
                    error = super::error_kind(&e),
                    "connector.revoke_spec_unavailable"
                );
                return false;
            }
        };
        let Some(revoker) = &spec.revoker else {
            return false;
        };
        let Ok(credential) = self.open(row).await else {
            return false;
        };
        match revoker
            .revoke(&credential, &config, &*self.ports.http)
            .await
        {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(error = super::error_kind(&e), "connector.revoke_failed");
                false
            }
        }
    }
}

#[cfg(test)]
mod test;
