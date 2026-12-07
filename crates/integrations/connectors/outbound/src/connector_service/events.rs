//! The connector service's events applied to `connector_connections`.

use super::apps::{self, ProviderCatalog};
use crate::connector_connections::{
    Applied, ConnectionStatus, ConnectorConnectionRow, ConnectorConnectionsRepo, EventChange,
};
use connector_core::model::ProviderId;
use connectors_core::models::{ConnectorId, ConnectorKey};
use connectors_core::service_events::{EventEffect, ServiceEvent, ServiceEvents};
use rootcause::Report;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// [`ServiceEvents`] over the table the source reads.
pub(crate) struct RepoServiceEvents {
    repo: ConnectorConnectionsRepo,
    catalog: Arc<ProviderCatalog>,
}

impl RepoServiceEvents {
    /// Events applied to `repo`, naming new connections from `catalog`.
    pub(crate) fn new(repo: ConnectorConnectionsRepo, catalog: Arc<ProviderCatalog>) -> Self {
        Self { repo, catalog }
    }

    /// The display name of a connection first heard of in an event: its
    /// provider's name, or the app's slug when the catalog can't be read.
    async fn name(&self, provider: &ProviderId, app: &ConnectorId) -> String {
        self.catalog
            .providers()
            .await
            .inspect_err(|error| {
                tracing::warn!(error = ?error, "could not read the connector service's catalog")
            })
            .ok()
            .and_then(|providers| {
                providers
                    .iter()
                    .find(|listed| listed.id == *provider)
                    .map(|listed| listed.name.clone())
            })
            .unwrap_or_else(|| app.as_str().to_owned())
    }
}

fn status(working: bool) -> ConnectionStatus {
    if working {
        ConnectionStatus::Active
    } else {
        ConnectionStatus::NeedsReauth
    }
}

#[async_trait::async_trait]
impl ServiceEvents for RepoServiceEvents {
    #[tracing::instrument(
        name = "connector_service.event",
        skip_all,
        fields(event_id = %event_id, sequence = sequence, kind = tracing::field::Empty, effect = tracing::field::Empty),
        err
    )]
    async fn apply(
        &self,
        event_id: &str,
        sequence: u64,
        event: ServiceEvent,
    ) -> Result<EventEffect, Report> {
        let span = tracing::Span::current();
        let effect = match event {
            ServiceEvent::Connected {
                user,
                connection_id,
                provider_id,
                account_label,
                working,
            } => {
                span.record("kind", "connected");
                let provider = ProviderId(provider_id);
                let Some(app) = apps::app_of(&provider) else {
                    tracing::warn!(provider = %provider.0, "an event names a provider that is no app");
                    return Ok(EventEffect::Quiet);
                };
                let row = ConnectorConnectionRow {
                    connection_id,
                    user: user.clone(),
                    app_slug: app.as_str().to_owned(),
                    account_label,
                    status: status(working),
                    enabled: true,
                    name: self.name(&provider, &app).await,
                    provider_id: provider.0,
                    // Kept for a row the user already has: an event never
                    // moves which connection counts.
                    connected_at: chrono::Utc::now(),
                };
                match self
                    .repo
                    .apply_event(event_id, sequence, &EventChange::Connected(row))
                    .await?
                {
                    Applied::Repeated => EventEffect::Repeated,
                    Applied::Superseded => EventEffect::Superseded,
                    // A connection the confirmed flow already stored was
                    // announced when it was stored: only one first heard of
                    // here is announced now.
                    Applied::Inserted(_) => EventEffect::Connected {
                        user,
                        key: ConnectorKey::App(app),
                    },
                    Applied::Updated(_) | Applied::Untouched | Applied::Removed { .. } => {
                        EventEffect::Quiet
                    }
                }
            }
            ServiceEvent::StatusChanged {
                user,
                connection_id,
                working,
            } => {
                span.record("kind", "status_changed");
                let change = EventChange::StatusChanged {
                    user,
                    connection_id,
                    status: status(working),
                };
                match self.repo.apply_event(event_id, sequence, &change).await? {
                    Applied::Repeated => EventEffect::Repeated,
                    Applied::Superseded => EventEffect::Superseded,
                    Applied::Inserted(_)
                    | Applied::Updated(_)
                    | Applied::Removed { .. }
                    | Applied::Untouched => EventEffect::Quiet,
                }
            }
            ServiceEvent::Disconnected {
                user,
                connection_id,
            } => {
                span.record("kind", "disconnected");
                let change = EventChange::Disconnected {
                    user: user.clone(),
                    connection_id,
                };
                match self.repo.apply_event(event_id, sequence, &change).await? {
                    Applied::Repeated => EventEffect::Repeated,
                    Applied::Superseded => EventEffect::Superseded,
                    Applied::Removed {
                        row: gone,
                        app_remains: false,
                    } => {
                        let app = ConnectorId::parse(&gone.app_slug).map_err(Report::new)?;
                        EventEffect::Removed {
                            user,
                            key: ConnectorKey::App(app),
                        }
                    }
                    Applied::Removed { .. }
                    | Applied::Inserted(_)
                    | Applied::Updated(_)
                    | Applied::Untouched => EventEffect::Quiet,
                }
            }
        };
        span.record(
            "effect",
            match &effect {
                EventEffect::Connected { .. } => "connected",
                EventEffect::Removed { .. } => "removed",
                EventEffect::Quiet => "quiet",
                EventEffect::Repeated => "repeated",
                EventEffect::Superseded => "superseded",
            },
        );
        Ok(effect)
    }
}
