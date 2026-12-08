//! The one place the crate's adapters are built: [`build`] turns a process's
//! configuration into [`Connectors`] over every source and the overlay
//! table, and [`compose`] also into what the routes need beside them: the
//! app catalog, the server sign-ins the OAuth callback finishes and the
//! connector's pushed events.
//!
//! Call one of them once per process, at startup: the overlay table's cache
//! and the connector's catalog cache live in what it builds.

use crate::app_directory::connector::{ConnectorAppCatalog, ConnectorAppDirectory};
use crate::app_directory::native::ShippedMetadata;
use crate::github_link::GithubLinkSource;
use crate::github_link::auth_service::AuthServiceGithubLink;
use crate::connector::{
    ConnectorAccess, ConnectorCatalog as ConnectorServiceCatalog, ConnectorEvents, ConnectorSource,
    GrantsRepo, RedisFlows,
};
use crate::connector_connections::ConnectionsRepo;
use crate::guarded_http::{AddressPolicy, McpHttp};
use crate::mcp_runtime::RmcpRuntime;
use crate::native::oauth::OAuthService;
use crate::native::pg_server_repo::PgServerRepo;
use crate::native::redis_state_store::RedisOAuthStateStore;
use crate::native::sign_in::OAuthSignIn;
use crate::native::source::NativeSource;
use crate::overlays::PgOverlayCatalog;
use authentication_service_client::AuthServiceClient;
use connectors_core::catalog::Overlays;
use connectors_core::discovery::{AppDirectory, Catalog};
use connectors_core::ports::{OverlayCatalog, ServerDirectory, Source};
use macro_env::Environment;
use mcp_toolset::McpServer;
use rootcause::Report;
use sqlx::PgPool;
use std::sync::Arc;
use url::Url;

#[cfg(test)]
mod test;

/// The services as this crate composes them: over rmcp sessions.
pub type Connectors = connectors_core::service::Connectors<RmcpRuntime>;
/// Proof that a connection may be dialed for MCP tools, over rmcp sessions.
pub type McpHandle = connectors_core::models::McpHandle<mcp_toolset::McpServer>;
/// Everything one user has, over rmcp sessions.
pub type McpConnections = connectors_core::models::McpConnections<mcp_toolset::McpServer>;
/// Proof that a session's scope allows a destination, over rmcp sessions.
pub type Permitted<'a> = connectors_core::models::Permitted<'a, mcp_toolset::McpServer>;

// The types a process fills [`ConnectorsConfig`] with, named here so the
// composition root never reaches into a source's module.
pub use crate::connector::ConnectorConfig;
pub use crate::connector::signing::{SigningKey, signer as connector_signer};
pub use crate::native::models::{AesKey, OAuthClientMetadata};
#[cfg(feature = "providers")]
pub use crate::native::provider_registry::PreRegisteredProviders;

/// What [`build`] needs from the process's configuration.
pub struct ConnectorsConfig {
    /// Where this process runs: which addresses user servers may resolve
    /// to.
    pub environment: Environment,
    /// The web app's origin, where a user links GitHub.
    pub app_origin: Url,
    /// The key native servers' credentials are encrypted with.
    pub mcp_credentials_key: AesKey,
    /// The OAuth client Macro signs in to native servers as.
    pub mcp_oauth_client: OAuthClientMetadata,
    /// Native servers that take Macro's registered client instead of
    /// registering one on the fly.
    #[cfg(feature = "providers")]
    pub mcp_pre_registered: PreRegisteredProviders,
    /// The connector service (ConnectV2), when this process is one of its
    /// OAuth clients (`CONNECTOR_CLIENT_ID`). Without it, no third-party app
    /// is offered: only GitHub and servers added by URL.
    pub connector: Option<ConnectorConfig>,
}

/// The catalog of connectable apps the `/connectors` routes and the
/// discovery tool browse.
pub type ConnectorCatalog = Catalog<Connectors>;

/// Finishing sign-ins to servers added by URL, which the OAuth callback
/// route runs.
pub use connectors_core::sign_in::ServerSignIns;

/// The connection services and what the routes need beside them, over one
/// set of adapters and caches.
pub struct Composed {
    /// The connection services.
    pub connectors: Connectors,
    /// The catalog of connectable apps, with statuses from `connectors`.
    pub catalog: ConnectorCatalog,
    /// Finishing sign-ins to servers by URL, for the OAuth callback route.
    pub sign_ins: ServerSignIns,
    /// The connector's pushed grant events, when this process is its client
    /// and has its pinned keys.
    pub connector_events: Option<ConnectorEvents>,
}

/// The connection services over every source this process is configured
/// for.
///
/// Native servers and the GitHub link are always on; the connector service
/// only with its client configuration.
pub fn build(
    config: ConnectorsConfig,
    pool: PgPool,
    redis: Arc<redis::Client>,
    auth_service: AuthServiceClient,
) -> Result<Connectors, Report> {
    compose(config, pool, redis, auth_service).map(|composed| composed.connectors)
}

/// [`build`], with the catalog and the server sign-ins the routes need.
///
/// The catalog lists the connector's apps and GitHub, with the metadata
/// shipped in `app_directory/native_apps.json` where the connector lists
/// none.
pub fn compose(
    config: ConnectorsConfig,
    pool: PgPool,
    redis: Arc<redis::Client>,
    auth_service: AuthServiceClient,
) -> Result<Composed, Report> {
    let http =
        McpHttp::new(AddressPolicy::for_environment(config.environment)).map_err(Report::new)?;

    // Native servers, signed in to with Macro's own OAuth client. GitHub's
    // row only keeps the link's toggle and name; the link source owns it.
    let servers = PgServerRepo::new(pool.clone(), config.mcp_credentials_key);
    let oauth = Arc::new(OAuthService::new(
        servers.clone(),
        RedisOAuthStateStore::new(redis.clone()),
        config.mcp_oauth_client.clone(),
        http.clone(),
        #[cfg(feature = "providers")]
        config.mcp_pre_registered,
    ));
    let sign_in = OAuthSignIn::new(Arc::clone(&oauth), &config.mcp_oauth_client)?;
    let servers = Arc::new(servers);
    let native = Arc::new(NativeSource::new(Arc::clone(&servers), oauth, http.clone()));
    let github = GithubLinkSource::new(
        Arc::new(AuthServiceGithubLink::new(auth_service)),
        servers,
        http,
        &config.app_origin,
    )?;

    // The connector service, with Macro as its OAuth client: grants sealed
    // with KMS, connections in their own table, connect flows in Redis.
    let connector_events_keys = config
        .connector
        .as_ref()
        .and_then(|connector| connector.events_jwks.clone());
    let connector = config.connector.map(|connector| {
        let grants = GrantsRepo::new(pool.clone(), connector.grant_cipher.clone());
        Arc::new(ConnectorAccess::new(connector, grants))
    });
    let connector_events = connector
        .clone()
        .zip(connector_events_keys)
        .map(|(access, keys)| ConnectorEvents::new(keys, access));

    let mut sources: Vec<Arc<dyn Source<McpServer>>> = vec![native.clone(), Arc::new(github)];
    if let Some(access) = &connector {
        sources.push(Arc::new(ConnectorSource::new(
            access.clone(),
            ConnectionsRepo::new(pool.clone()),
            Arc::new(RedisFlows::new(redis)),
        )));
    }

    let overlays = SharedOverlays(Arc::new(PgOverlayCatalog::new(pool)));
    let catalog = connector.map(|access| {
        Arc::new(ConnectorServiceCatalog(access)) as Arc<dyn ConnectorAppCatalog>
    });
    let directory: Arc<dyn AppDirectory> = Arc::new(ConnectorAppDirectory::new(
        catalog,
        Arc::new(ShippedMetadata::load()?),
    ));

    let connectors = Connectors::new(
        sources,
        Some(native as Arc<dyn ServerDirectory<McpServer>>),
        overlays.clone(),
    );

    Ok(Composed {
        catalog: Catalog::new(directory, connectors.clone()),
        sign_ins: ServerSignIns::new(Arc::new(sign_in), overlays),
        connectors,
        connector_events,
    })
}

/// One overlay table and its cache, read by the services and the sign-ins.
#[derive(Clone)]
struct SharedOverlays(Arc<PgOverlayCatalog>);

impl OverlayCatalog for SharedOverlays {
    async fn overlays(&self) -> Result<Overlays, Report> {
        self.0.overlays().await
    }
}
