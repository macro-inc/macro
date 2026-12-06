//! `Secrets` in memory.

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use connector_core::model::{ProviderId, ProviderSecrets, Result};
use connector_core::ports::outbound::Secrets;

/// `Secrets` in memory. An unknown provider is `NotFound`.
#[derive(Default)]
pub struct MemSecrets {
    by_provider: Mutex<BTreeMap<ProviderId, ProviderSecrets>>,
}

impl MemSecrets {
    /// No providers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Stores (or replaces) a provider's secrets.
    pub fn put(&self, id: ProviderId, secrets: ProviderSecrets) {
        let _ = (id, secrets, &self.by_provider);
        todo!("MemSecrets::put")
    }
}

#[async_trait]
impl Secrets for MemSecrets {
    async fn provider(&self, _id: &ProviderId) -> Result<ProviderSecrets> {
        todo!("MemSecrets::provider")
    }
}
