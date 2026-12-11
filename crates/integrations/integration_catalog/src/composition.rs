//! The one place the sources are built: [`compose`] turns a process's
//! [`CatalogConfig`] into the connectors services over every source it has
//! credentials for, each registered with its capabilities in one
//! [`SourceSet`], and into what the routes need beside them: the catalog's
//! one write path, the audit sink and the vendors' own routes.
//!
//! Call it once per process, at startup: the catalog tables' cache and each
//! source's catalog cache live in what it builds. Whether a built source
//! serves anything is the catalog tables' answer (`integrations`,
//! `sources`), the same for every user; nothing here is a flag.

use crate::config::CatalogConfig;
use crate::store::{PgCatalogStore, PgCatalogWriter};
use authentication_service_rpc::{AccountLinks, ProviderTokens};
use integrations_core::catalog_admin::{CatalogAdmin, CatalogAdminService};
use integrations_core::ports::CatalogStore;
use integrations_core::served::AuditSink;
use integrations_core::source::{Registered, SourceId, SourceSet};
use integrations_outbound::app_metadata::ShippedMetadata;
use integrations_outbound::guarded_http::{AddressPolicy, McpHttp};
use integrations_outbound::hosted_apps::MacroAppIds;
use integrations_outbound::mcp_servers::oauth::OAuthService;
use integrations_outbound::mcp_servers::pg_server_repo::PgServerRepo;
use integrations_outbound::mcp_servers::redis_state_store::RedisOAuthStateStore;
use integrations_outbound::overlays::{OverlayCatalog, PgOverlayCatalog};
use integrations_outbound::redirects::VendorRedirects;
use mcp_toolset::McpServer;
use rootcause::Report;
use source_composio::{
    ComposioAppCatalog, ComposioClient, ComposioRepo, ComposioSource, ComposioVendor, RedisLinks,
};
use source_custom::CustomSource;
use source_macro_connect::connector_connections::ConnectionsRepo;
use source_macro_connect::{
    ClientJwks, ConnectorAccess, ConnectorEvents, ConnectorLoginCheck, ConnectorSource, GrantsRepo,
    RedisFlows,
};
use source_nango::{NangoAppCatalog, NangoClient, NangoRepo, NangoSource, NangoVendor};
use source_native::NativeSource;
use source_native::auth_service::AuthServiceGithubLink;
use source_pipedream::{PipedreamRepo, PipedreamSource};
use sqlx::PgPool;
use std::sync::Arc;
use tracing::Instrument;

#[cfg(test)]
mod test;

use integrations_core::mcp_runtime::Connectors;

/// The catalog of connectable apps the `/connectors` routes and the
/// discovery tool browse: the services themselves.
pub type ConnectorCatalog = Connectors;

/// The connection services and what the routes need beside them, over one
/// set of sources and caches.
pub struct Composed {
    /// The connection services.
    pub connectors: Connectors,
    /// The catalog of connectable apps (the same services).
    pub catalog: ConnectorCatalog,
    /// The catalog tables' one write path, for the internal catalog routes.
    pub catalog_admin: Arc<dyn CatalogAdminService>,
    /// Where every call through a connection is recorded: the services
    /// record API and in-process tool calls; hand it to the egress proxy
    /// for a sandbox's exchanges.
    pub audit: Arc<dyn AuditSink>,
    /// Macro's OAuth client metadata document, which the public callbacks
    /// publish as its client id.
    pub client_metadata: serde_json::Value,
    /// The connector's pushed grant events, when this process is its client.
    connector_events: Option<ConnectorEvents>,
    /// The startup check of Macro's signed login to the connector.
    connector_login_check: Option<ConnectorLoginCheck>,
    /// The public keys to publish as the connector's client.
    client_jwks: Option<ClientJwks>,
    /// The catalog tables, read once at start so the sources they name
    /// that this process has no handler for are logged at deploy.
    startup_catalog: Arc<PgCatalogStore>,
}

impl Composed {
    /// The routes vendors call, which every process serving the
    /// `/connectors` routes mounts: the connector's pushed grant events and
    /// the client keys Macro publishes to it (404 where none are).
    pub fn vendor_routes<Global>(&self) -> axum::Router<Global>
    where
        Global: Clone + Send + Sync + 'static,
    {
        source_macro_connect::routes::vendor_routes(
            self.connector_events.clone(),
            self.client_jwks.clone(),
        )
    }

    /// Start what runs beside the services: one read of the catalog tables,
    /// which logs the sources they name that this process has no handler
    /// for, and one real signed login to the connector with this process's
    /// own client key, so a key or JWKS mistake shows at deploy. It never
    /// fails startup.
    pub fn start(&self) {
        let catalog = Arc::clone(&self.startup_catalog);
        tokio::spawn(
            async move {
                if let Err(error) = catalog.read().await {
                    tracing::warn!(error = ?error, "the catalog tables could not be read at start");
                }
            }
            .instrument(tracing::info_span!("connectors.catalog.startup_read")),
        );
        if let Some(check) = self.connector_login_check.clone() {
            tokio::spawn(
                async move {
                    check.run().await;
                }
                .in_current_span(),
            );
        }
    }
}

/// The connection services over every source `config` has credentials for.
///
/// Native (the GitHub link and the built-in vendor servers), custom (servers
/// added by URL) and Pipedream's rows (listed, never called) are always built; the
/// connector service, Nango and Composio only with their credentials.
pub fn compose<Auth: ProviderTokens + AccountLinks>(
    config: CatalogConfig,
    pool: PgPool,
    redis: Arc<redis::Client>,
    auth_service: Auth,
) -> Result<Composed, Report> {
    let policy = AddressPolicy::for_environment(config.environment);
    let client_metadata = serde_json::to_value(&config.mcp_oauth_client).map_err(Report::new)?;
    let http = McpHttp::new(policy).map_err(Report::new)?;
    let shipped = Arc::new(ShippedMetadata::load()?);
    // The app ids a vendor's own slug is matched against.
    let app_ids = Arc::new(MacroAppIds::load()?);

    // Servers, signed in to with Macro's own OAuth client. GitHub's row
    // only keeps the link's toggle and name; the link source owns it.
    let servers = PgServerRepo::new(pool.clone(), config.mcp_credentials_key);
    let oauth = Arc::new(OAuthService::new(
        servers.clone(),
        RedisOAuthStateStore::new(redis.clone()),
        config.mcp_oauth_client.clone(),
        http.clone(),
        config.mcp_pre_registered,
    ));
    let servers = Arc::new(servers);
    let overlays: Arc<dyn OverlayCatalog> = Arc::new(PgOverlayCatalog::new(pool.clone()));
    let native = Arc::new(NativeSource::new(
        Arc::new(AuthServiceGithubLink::new(auth_service)),
        Arc::clone(&servers),
        Arc::clone(&oauth),
        http.clone(),
        Arc::clone(&overlays),
        Arc::clone(&shipped),
        &config.app_origin,
    )?);
    let custom = Arc::new(CustomSource::new(servers, oauth, http, overlays));
    let pipedream = Arc::new(PipedreamSource::new(
        PipedreamRepo::new(pool.clone()),
        &ShippedMetadata::pipedream_snapshot()?,
    ));

    let mut entries: Vec<Registered<McpServer>> = vec![
        Registered::new(native),
        Registered::new(custom.clone()).servers(custom),
        Registered::new(pipedream),
    ];

    // The connector service, with Macro as its OAuth client: grants sealed
    // with KMS, connections in their own table, connect flows in Redis.
    let mut connector_events = None;
    let mut connector_login_check = None;
    if let Some(connector) = config.connector {
        let grants = GrantsRepo::new(pool.clone(), connector.grant_cipher.clone());
        // Vendors' redirects resolve under the same address policy as
        // users' servers: no private addresses outside a local stack.
        let access = Arc::new(ConnectorAccess::new(
            connector,
            grants,
            VendorRedirects::new(policy)?,
        ));
        // Its pushed events, verified against the keys it publishes at
        // `{api origin}/jwks.json` (fetched, never pinned).
        connector_events = Some(ConnectorEvents::new(Arc::clone(&access))?);
        connector_login_check = Some(ConnectorLoginCheck::new(Arc::clone(&access)));
        let source = Arc::new(ConnectorSource::new(
            access,
            ConnectionsRepo::new(pool.clone()),
            Arc::new(RedisFlows::new(redis.clone())),
        ));
        entries.push(Registered::new(source.clone()).holders(source));
    }

    // Nango: its apps are its environment's integrations, read from Nango.
    if let Some(client) = config.nango {
        let vendor: Arc<dyn NangoVendor> = Arc::new(NangoClient::new(
            client,
            config.environment,
            VendorRedirects::new(policy)?,
        )?);
        let apps = Arc::new(NangoAppCatalog::new(
            Arc::clone(&vendor),
            Arc::clone(&app_ids),
            Arc::clone(&shipped),
        ));
        let source = Arc::new(NangoSource::new(
            vendor,
            NangoRepo::new(pool.clone()),
            apps,
        )?);
        entries.push(Registered::new(source.clone()).holders(source));
    }

    // Composio: its apps are its project's enabled auth configs.
    if let Some(client) = config.composio {
        let vendor: Arc<dyn ComposioVendor> =
            Arc::new(ComposioClient::new(client, config.environment)?);
        let apps = Arc::new(ComposioAppCatalog::new(
            Arc::clone(&vendor),
            app_ids,
            shipped,
        ));
        let source = Arc::new(ComposioSource::new(
            vendor,
            ComposioRepo::new(pool.clone()),
            apps,
            Arc::new(RedisLinks::new(redis)),
        ));
        entries.push(Registered::new(source.clone()).holders(source));
    }

    let sources = SourceSet::new(entries).map_err(Report::new)?;
    let ids: Vec<SourceId> = sources
        .iter()
        .map(|entry| entry.source().info().id)
        .collect();
    // The catalog tables, read through one cache by every service.
    let catalog = PgCatalogStore::new(pool.clone(), ids.clone());
    let audit: Arc<dyn AuditSink> = Arc::new(integrations_outbound::audit::TracingAuditSink);
    let admin_sources = Arc::new(sources.clone());
    let connectors = Connectors::new(sources, catalog, Arc::clone(&audit));
    // Each source's own catalog checks the rows written for it.
    let catalog_admin: Arc<dyn CatalogAdminService> = Arc::new(CatalogAdmin::new(
        admin_sources,
        Arc::new(PgCatalogWriter::new(pool.clone(), ids.clone())),
        PgCatalogStore::uncached(pool.clone(), ids.clone()),
    ));
    let startup_catalog = Arc::new(PgCatalogStore::uncached(pool, ids));

    Ok(Composed {
        catalog: connectors.clone(),
        connectors,
        catalog_admin,
        audit,
        client_metadata,
        connector_events,
        connector_login_check,
        client_jwks: config.client_jwks,
        startup_catalog,
    })
}
