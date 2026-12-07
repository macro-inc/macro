//! STUB, to be replaced by `crate::mcp::Mcp` (builder connector-mcp).
//!
//! The catalog routes MCP servers named by URL, and definitions whose
//! connect is `mcp_oauth`, to MCP through exactly this interface. Until
//! `crate::mcp` lands, every route answers `Unavailable`. To switch, delete
//! this file and point `catalog::Mcp` at `crate::mcp::Mcp`.

use std::sync::Arc;

use url::Url;

use super::CatalogEnv;
use crate::model::{ConnectionConfig, Error, ProviderId, Result};
use crate::provider::ProviderSpec;
use crate::provider_def::ProviderDef;

/// MCP discovery and authorization, as the catalog calls it.
pub struct Mcp;

impl Mcp {
    /// Built once per catalog (it holds the discovery cache).
    pub fn new(_env: &CatalogEnv) -> Result<Mcp> {
        Ok(Mcp)
    }

    /// `for_target(ConnectTarget::McpServer(url))`.
    pub fn for_server(&self, _url: &Url) -> Result<(ProviderId, Arc<ProviderSpec>)> {
        Err(Error::Unavailable)
    }

    /// `Catalog::get` for a server named by URL; `None` when `id` isn't one.
    pub fn for_stored(
        &self,
        _id: &ProviderId,
        _config: &ConnectionConfig,
    ) -> Option<Result<Arc<ProviderSpec>>> {
        None
    }

    /// A resolved definition whose connect is `mcp_oauth`.
    pub fn for_def(&self, _def: &ProviderDef) -> Result<ProviderSpec> {
        Err(Error::Unavailable)
    }
}
