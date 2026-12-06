//! Builds provider specs: from definitions for catalog apps, from discovery for
//! MCP servers named by URL.
//!
//! Stub. `new` only keeps its inputs; checking and building are `todo!()`.

use std::sync::Arc;

use async_trait::async_trait;
use url::Url;

use crate::model::{ConnectTarget, ConnectionConfig, Provider, ProviderId, Result};
use crate::ports::outbound::{ClientRegistry, Clock, Secrets};
use crate::provider::{Catalog, ProviderSpec};
use crate::provider_def::ProviderDef;

/// What the catalog needs beyond the definitions.
#[derive(Clone)]
pub struct CatalogEnv {
    /// Each provider's clients and keys, read when its spec is built.
    pub secrets: Arc<dyn Secrets>,
    /// Clients registered at MCP authorization servers (DCR).
    pub clients: Arc<dyn ClientRegistry>,
    pub clock: Arc<dyn Clock>,
    /// The service's public origin. The OAuth callback
    /// (`/v1/oauth/callback`) and the CIMD client ID
    /// (`/v1/oauth/client-metadata.json`) derive from it.
    pub public_origin: Url,
}

/// The catalog the service runs on: one spec per definition, plus MCP servers
/// discovered by URL.
pub struct DefinitionCatalog {
    defs: Vec<ProviderDef>,
    env: CatalogEnv,
}

impl DefinitionCatalog {
    /// Keeps the definitions; nothing is checked or built yet.
    pub fn new(defs: Vec<ProviderDef>, env: CatalogEnv) -> Self {
        DefinitionCatalog { defs, env }
    }

    /// Checks every definition with its secrets and hooks, and reports every
    /// problem at once (`Invalid`). The service runs it at startup, so a bad
    /// definition stops a deploy instead of failing a user's call.
    pub async fn check(&self) -> Result<()> {
        let _ = (&self.defs, &self.env);
        todo!("DefinitionCatalog::check")
    }
}

#[async_trait]
impl Catalog for DefinitionCatalog {
    async fn list(&self) -> Result<Vec<Provider>> {
        todo!("Catalog::list")
    }

    async fn get(&self, _id: &ProviderId, _config: &ConnectionConfig) -> Result<Arc<ProviderSpec>> {
        todo!("Catalog::get")
    }

    async fn for_target(&self, _target: &ConnectTarget) -> Result<(ProviderId, Arc<ProviderSpec>)> {
        todo!("Catalog::for_target")
    }
}
