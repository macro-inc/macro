//! Pipedream as a [`Source`], from Macro's own rows only.
//!
//! Pipedream is never called: connecting is refused as unavailable, every
//! call through a connection fails as unavailable, and removing deletes the
//! row without revoking anything at Pipedream. Its connections are still
//! listed, so users see what they held and can remove it; the catalog's
//! rows (every Pipedream row deprecated) tell them to reconnect elsewhere.

use crate::repo::{PipedreamRepo, PipedreamRow};
use integrations_core::models::{
    ApiBytesResponse, ApiRequest, ApiResponse, ConnectStep, ConnectorKey, Upstream,
    VendorRevocation,
};
use integrations_core::ports::{GrantState, SourceRefusal};
use integrations_core::served::{ConnectionRef, ServedBy, ServedResult};
use integrations_core::serving::{EndpointName, SourceApp, SourceAppId};
use integrations_core::source::{
    ApiConnection, ApiConnectionTraits, ApiTraits, ConnectRequest, ConnectionChange, Dialed,
    Finish, Finished, McpConnection, Provider, Removal, RemoveMode, Source, SourceConnection,
    SourceId, SourceInfo, UserId,
};
use integrations_outbound::app_metadata::ShippedMetadata;
use integrations_outbound::icons;
use mcp_toolset::McpServer;
use rootcause::Report;
use std::sync::Arc;
use upstream_error::{UpstreamError, UpstreamFailure};

#[cfg(test)]
mod test;

/// Pipedream's `sources.id`.
pub const ID: SourceId = SourceId::new("pipedream");

/// What users are told provides a Pipedream connection.
const PROVIDER: Provider = Provider {
    key: "pipedream",
    name: "Pipedream",
    third_party: true,
};

/// How an unavailable call names the service, never Pipedream by name.
const UPSTREAM_SERVICE: &str = "The app connection service";

/// Pipedream slugs once spelled another way, with the slug they fold to: a
/// connection stored under either is to the same app.
const ALIASES: &[(&str, &str)] = &[("slack_v2", "slack")];

/// Pipedream slugs of an app it also listed under the slug Macro calls the
/// app, each with that slug. Both have a catalog row, so a connection under
/// the old slug is listed only as the app it is to.
const FOLDED: &[(&str, &str)] = &[
    ("apollo_io_oauth", "apollo_io"),
    ("linear_app", "linear"),
    ("monday_oauth", "monday"),
];

/// Every spelling of the app `slug` is stored under: itself, then the slug
/// it is an alias of; only the slug it folds onto when it is folded.
fn spellings(slug: &str) -> Vec<&str> {
    if let Some((_, app)) = FOLDED.iter().find(|(folded, _)| *folded == slug) {
        return vec![app];
    }
    let mut spellings = vec![slug];
    spellings.extend(
        ALIASES
            .iter()
            .filter(|(alias, _)| *alias == slug)
            .map(|(_, canonical)| *canonical),
    );
    spellings
}

/// The refusal of anything that would reach Pipedream: an [`UpstreamError`],
/// so the service answers it as an outage.
pub fn unavailable() -> Report {
    Report::new(UpstreamError {
        service: UPSTREAM_SERVICE,
        failure: UpstreamFailure::Unavailable,
    })
    .context("Pipedream is not called: its connections are kept only to be listed and removed")
    .into_dynamic()
}

/// Pipedream as a [`Source`], over Macro's rows and the stored snapshot of
/// its app directory.
pub struct PipedreamSource {
    repo: PipedreamRepo,
    apps: Arc<Vec<SourceApp>>,
}

impl PipedreamSource {
    /// A source over `repo`, listing the apps of `snapshot` (the stored
    /// copy of Pipedream's directory, `ShippedMetadata::pipedream_snapshot`).
    pub fn new(repo: PipedreamRepo, snapshot: &ShippedMetadata) -> Self {
        let mut apps: Vec<SourceApp> = snapshot
            .apps()
            .map(|app| {
                // The snapshot's icon for the app, else a monogram.
                SourceApp::new(
                    SourceAppId::from(&app.id),
                    [EndpointName::mcp(), EndpointName::api()],
                    icons::vendor_or_monogram(app.icon_url.as_deref(), &app.name),
                )
                .named(Some(app.name.clone()))
                .described(app.description.clone(), app.categories.clone())
            })
            .collect();
        apps.sort_by(|left, right| left.id.cmp(&right.id));
        Self {
            repo,
            apps: Arc::new(apps),
        }
    }

    /// The stored slug a key names: the source's own handle.
    fn slug(key: &ConnectorKey) -> Result<&str, Report> {
        match key {
            ConnectorKey::App(app) => Ok(app.as_str()),
            ConnectorKey::Server(_) => {
                Err(Report::new(SourceRefusal::Unsupported(key.clone())).into_dynamic())
            }
        }
    }

    fn connection(row: PipedreamRow) -> Result<SourceConnection<McpServer>, Report> {
        let key = ConnectorKey::App(
            integrations_core::models::ConnectorId::parse(&row.app_slug).map_err(Report::new)?,
        );
        let apps = spellings(&row.app_slug)
            .into_iter()
            .filter_map(|slug| SourceAppId::parse(slug).ok())
            .collect();
        let by = ServedBy::new(
            ID,
            integrations_outbound::served_app(&row.app_slug),
            ConnectionRef::new(row.account_id.as_str()),
        );
        let unavailable = Arc::new(Unavailable { by });

        Ok(SourceConnection {
            integration: integrations_core::models::ConnectorId::parse(&row.integration_id).ok(),
            id: ConnectionRef::new(row.account_id),
            key,
            apps,
            name: row.server_name,
            icon: None,
            enabled: row.enabled,
            // Pipedream refreshed its grants itself; whether one still works
            // is not known without calling it, which never happens.
            grant: GrantState::Working,
            auth: None,
            mcp: Some(unavailable.clone()),
            api: Some(unavailable),
        })
    }
}

#[async_trait::async_trait]
impl Source<McpServer> for PipedreamSource {
    fn info(&self) -> SourceInfo {
        SourceInfo {
            id: ID,
            provider: PROVIDER,
            api: ApiTraits {
                names_account: true,
                downloads: true,
            },
        }
    }

    async fn apps(&self) -> Result<Vec<SourceApp>, Report> {
        Ok(self.apps.as_ref().clone())
    }

    #[tracing::instrument(name = "pipedream.connections", skip_all, fields(connections = tracing::field::Empty), err)]
    async fn connections(&self, user: &UserId) -> Result<Vec<SourceConnection<McpServer>>, Report> {
        let rows = self.repo.list(user).await?;
        // A row under a slug that is not one cannot be any app; skip it
        // rather than fail every other connection.
        let connections: Vec<_> = rows
            .into_iter()
            .filter_map(|row| {
                Self::connection(row)
                    .inspect_err(|error| tracing::warn!(error = ?error, "skipping a malformed Pipedream row"))
                    .ok()
            })
            .collect();
        tracing::Span::current().record("connections", connections.len());
        Ok(connections)
    }

    /// Pipedream takes no new connections.
    async fn connect(&self, _request: ConnectRequest<'_>) -> Result<ConnectStep, Report> {
        Err(unavailable())
    }

    /// No flow is ever started here.
    async fn finish(&self, _finish: Finish<'_>) -> Result<Option<Finished>, Report> {
        Ok(None)
    }

    #[tracing::instrument(name = "pipedream.update", skip(self, user, change), fields(key = %key), err)]
    async fn update(
        &self,
        user: &UserId,
        key: &ConnectorKey,
        change: &ConnectionChange,
    ) -> Result<(), Report> {
        let slugs = [Self::slug(key)?];
        let changed = match change {
            ConnectionChange::Enabled(enabled) => {
                self.repo.set_enabled(user, &slugs, *enabled).await?
            }
            ConnectionChange::Name(name) => {
                let name = name.trim();
                if name.is_empty() {
                    return Err(SourceRefusal::EmptyName.into());
                }
                self.repo.rename(user, &slugs, name).await?
            }
            ConnectionChange::StaticAuth(_) => {
                return Err(SourceRefusal::Unsupported(key.clone()).into());
            }
        };
        if changed == 0 {
            return Err(Report::new(SourceRefusal::NotFound(key.clone())).into_dynamic());
        }
        Ok(())
    }

    /// Delete the row. Nothing is revoked at Pipedream, in either mode:
    /// it is never called, and an account closure must not be held up by a
    /// grant Macro can no longer reach.
    #[tracing::instrument(name = "pipedream.remove", skip(self, user), fields(key = %key), err)]
    async fn remove(
        &self,
        user: &UserId,
        key: &ConnectorKey,
        _mode: RemoveMode,
    ) -> Result<Removal, Report> {
        let slug = Self::slug(key)?;
        self.repo.delete(user, &[slug]).await?;
        Ok(Removal {
            revocation: Some(VendorRevocation::NotRevocable),
        })
    }
}

/// A Pipedream connection: listed, never called.
struct Unavailable {
    by: ServedBy,
}

#[async_trait::async_trait]
impl McpConnection<McpServer> for Unavailable {
    async fn dial(&self) -> Result<Vec<Dialed<McpServer>>, Report> {
        Err(unavailable())
    }

    async fn upstream(&self) -> Result<Upstream, Report> {
        Err(unavailable())
    }
}

#[async_trait::async_trait]
impl ApiConnection for Unavailable {
    fn traits(&self) -> ApiConnectionTraits<'_> {
        ApiConnectionTraits {
            identity: Some(self.by.connection.as_str()),
            downloads: true,
        }
    }

    async fn call(&self, _request: ApiRequest) -> ServedResult<ApiResponse> {
        Err(self.by.clone().serve(unavailable()))
    }

    async fn call_bytes(
        &self,
        _request: ApiRequest,
        _limit: u64,
    ) -> ServedResult<ApiBytesResponse> {
        Err(self.by.clone().serve(unavailable()))
    }
}
