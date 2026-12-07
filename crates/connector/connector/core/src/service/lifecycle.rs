//! `Connections`: seeing and removing connections.
//!
//! Disconnect revokes the grant at the provider where its spec can (with
//! the client that issued it), then deletes the row whatever the provider
//! said, and tells Macro. Deleting doesn't revoke upstream: the span's
//! `revoke` says what happened there (`revoked`, `not_revocable` when
//! nothing could be sent, `failed` when the provider refused, was down, or
//! the credential couldn't be read), and a failure is logged as
//! `connector.revoke_failed`.

use async_trait::async_trait;
use tracing::Instrument;

use super::ConnectorService;
use crate::conventions::with_issuing_client;
use crate::model::{Connection, ConnectionId, Event, MacroUserId, Result, StoredConnection};
use crate::ports::inbound::Connections;
use crate::provider::Revocation;

/// What disconnect did about the grant upstream: the `revoke` span field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Upstream {
    Revoked,
    NotRevocable,
    Failed,
}

impl Upstream {
    fn as_str(self) -> &'static str {
        match self {
            Upstream::Revoked => "revoked",
            Upstream::NotRevocable => "not_revocable",
            Upstream::Failed => "failed",
        }
    }
}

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
            revoke = tracing::field::Empty,
        );
        async {
            let row = self.ports.connections.get(user, id).await?;
            tracing::Span::current().record("provider", row.connection.provider.0.as_str());
            let upstream = self.revoke_upstream(&row).await;
            tracing::Span::current().record("revoke", upstream.as_str());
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
    /// revoke, is down, or refuses doesn't stop the delete. What came of it.
    async fn revoke_upstream(&self, row: &StoredConnection) -> Upstream {
        let config = with_issuing_client(&row.config, row.client.as_ref());
        let spec = match self.catalog.get(&row.connection.provider, &config).await {
            Ok(spec) => spec,
            Err(e) => {
                tracing::warn!(
                    error = super::error_kind(&e),
                    "connector.revoke_spec_unavailable"
                );
                return Upstream::Failed;
            }
        };
        let Some(revoker) = &spec.revoker else {
            return Upstream::NotRevocable;
        };
        let credential = match self.open(row).await {
            Ok(credential) => credential,
            Err(e) => {
                tracing::warn!(error = super::error_kind(&e), "connector.revoke_failed");
                return Upstream::Failed;
            }
        };
        match revoker
            .revoke(&credential, &config, &*self.ports.http)
            .await
        {
            Ok(Revocation::Revoked) => Upstream::Revoked,
            Ok(Revocation::NotRevocable) => Upstream::NotRevocable,
            Err(e) => {
                // A refusal's message is the service's own words and the
                // provider's OAuth error code; never a token or body.
                let reason = match &e {
                    crate::model::Error::Invalid(m) => m.as_str(),
                    _ => "",
                };
                tracing::warn!(
                    error = super::error_kind(&e),
                    reason,
                    "connector.revoke_failed"
                );
                Upstream::Failed
            }
        }
    }
}

#[cfg(test)]
mod test;
