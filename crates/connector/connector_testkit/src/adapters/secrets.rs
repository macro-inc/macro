//! `Secrets` in memory.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use async_trait::async_trait;
use connector_core::model::{Error, ProviderId, ProviderSecrets, Result};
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
        self.by_provider
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, secrets);
    }

    /// The providers holding secrets, sorted.
    pub fn ids(&self) -> Vec<ProviderId> {
        self.by_provider
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .cloned()
            .collect()
    }
}

#[async_trait]
impl Secrets for MemSecrets {
    async fn provider(&self, id: &ProviderId) -> Result<ProviderSecrets> {
        self.by_provider
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .cloned()
            .ok_or(Error::NotFound)
    }
}
