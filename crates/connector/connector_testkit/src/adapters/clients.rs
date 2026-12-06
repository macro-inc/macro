//! `ClientRegistry` in memory.

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use connector_core::model::{ClientId, OAuthClient, Result};
use connector_core::ports::outbound::ClientRegistry;
use url::Url;

/// `ClientRegistry` in memory: every client ever registered per issuer, one current.
#[derive(Default)]
pub struct MemClientRegistry {
    by_issuer: Mutex<BTreeMap<Url, Vec<OAuthClient>>>,
}

impl MemClientRegistry {
    /// No clients.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every client registered at `issuer`, oldest first, for assertions.
    pub fn all(&self, issuer: &Url) -> Vec<OAuthClient> {
        let _ = (issuer, &self.by_issuer);
        todo!("MemClientRegistry::all")
    }
}

#[async_trait]
impl ClientRegistry for MemClientRegistry {
    async fn current(&self, _issuer: &Url) -> Result<Option<OAuthClient>> {
        todo!("MemClientRegistry::current")
    }

    async fn get(&self, _issuer: &Url, _id: &ClientId) -> Result<Option<OAuthClient>> {
        todo!("MemClientRegistry::get")
    }

    async fn put_if_absent(&self, _issuer: &Url, _client: OAuthClient) -> Result<OAuthClient> {
        todo!("MemClientRegistry::put_if_absent")
    }
}
