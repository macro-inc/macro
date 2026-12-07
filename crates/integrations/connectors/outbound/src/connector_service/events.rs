//! The connector service's events applied to `connector_connections`.

use super::apps::{self, ProviderCatalog};
use crate::connector_connections::{
    Applied, ConnectionStatus, ConnectorConnectionRow, ConnectorConnectionsRepo, EventChange,
};
use connector_core::model::ProviderId;
use connectors_core::catalog;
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
        fields(event_id = %event_id, kind = tracing::field::Empty, effect = tracing::field::Empty),
        err
    )]
    async fn apply(&self, event_id: &str, event: ServiceEvent) -> Result<EventEffect, Report> {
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
                    .apply_event(event_id, &EventChange::Connected(row))
                    .await?
                {
                    Applied::Repeated => EventEffect::Repeated,
                    Applied::Now { row: Some(_) } => EventEffect::Connected {
                        user,
                        key: ConnectorKey::App(app),
                    },
                    Applied::Now { row: None } => EventEffect::Quiet,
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
                match self.repo.apply_event(event_id, &change).await? {
                    Applied::Repeated => EventEffect::Repeated,
                    Applied::Now { .. } => EventEffect::Quiet,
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
                match self.repo.apply_event(event_id, &change).await? {
                    Applied::Repeated => EventEffect::Repeated,
                    Applied::Now { row: None } => EventEffect::Quiet,
                    Applied::Now { row: Some(gone) } => {
                        let app = ConnectorId::parse(&gone.app_slug).map_err(Report::new)?;
                        let slugs = catalog::slugs_of(&app);
                        let remaining = self
                            .repo
                            .list(&user)
                            .await?
                            .into_iter()
                            .any(|row| slugs.contains(&row.app_slug.as_str()));
                        if remaining {
                            EventEffect::Quiet
                        } else {
                            EventEffect::Removed {
                                user,
                                key: ConnectorKey::App(app),
                            }
                        }
                    }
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
            },
        );
        Ok(effect)
    }
}
