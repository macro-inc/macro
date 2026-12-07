//! Environment-backed startup configuration. Queue/URL overrides use shared types.

use datastore_env_vars::DatabaseUrl;
use macro_env::Environment;
use macro_env_var::env_vars;

env_vars! {
    /// Worker leaf certificate issued by the internal RPC CA.
    pub struct InternalRpcCertificate;
    /// Private key that matches the worker's RPC leaf.
    pub struct InternalRpcPrivateKey;
    /// Internal RPC CA bundle.
    pub struct InternalRpcCaBundle;
}
use {
    slack_integration_core::models::ImportError, slack_integration_inbound::worker::WorkerConfig,
};

#[cfg(test)]
mod test;

/// Settings supplied by the deployment, never by an import archive.
#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct Config {
    /// MacroDB connection URL.
    pub database_url: DatabaseUrl,
    /// Immutable temporary archive object bucket.
    pub upload_staging_bucket: String,
    /// Environment that hosts the search processing listener.
    #[macro_config_default(Environment::new_or_prod())]
    pub environment: Environment,
    /// Leaf certificate for the worker's service identity.
    pub internal_rpc_certificate: InternalRpcCertificate,
    /// Private key of the worker's service identity.
    pub internal_rpc_private_key: InternalRpcPrivateKey,
    /// CA bundle used to verify the search processing listener.
    pub internal_rpc_ca_bundle: InternalRpcCaBundle,
    /// Pause new claims and outbox sends, not reconciliation or queues.
    #[macro_config_default(false)]
    pub slack_import_enabled: bool,
    /// Initially one; fail startup above two rather than silently widening work.
    #[macro_config_default(1)]
    pub slack_import_concurrency: u8,
}

impl Config {
    /// Fail fast before polling queues.
    pub fn worker(&self) -> Result<WorkerConfig, ImportError> {
        WorkerConfig::new(self.slack_import_enabled, self.slack_import_concurrency, 5)
    }
}
