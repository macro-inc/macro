//! Whether Macro can read a source's API for a user, from the connectors
//! services: an app the connector catalog lists for MCP only (or not at
//! all) is not available to import from, connected or not.

use std::sync::Arc;

use connectors_core::service::ApiConnectionsService;
use macro_user_id::user_id::MacroUserIdStr;

use import_core::models::ImportSource;
use import_core::ports::SourceApiAccess;

#[cfg(test)]
mod test;

/// [`SourceApiAccess`] over the host's connectors services.
pub struct ConnectorsApiAccess<S>(pub Arc<S>);

#[async_trait::async_trait]
impl<S: ApiConnectionsService> SourceApiAccess for ConnectorsApiAccess<S> {
    async fn reachable(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
    ) -> anyhow::Result<bool> {
        let app = source.connector()?;
        Ok(self.0.provides_api(user, &app).await?)
    }
}
