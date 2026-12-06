//! `ClientRegistry` in memory.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use async_trait::async_trait;
use connector_core::model::{ClientId, OAuthClient, Result};
use connector_core::ports::outbound::ClientRegistry;
use url::Url;

/// `ClientRegistry` in memory: every client ever registered per issuer, one current.
///
/// A client enters only by becoming current: as the winner of `put_if_absent`
/// or through [`MemClientRegistry::replace`]. A `put_if_absent` that loses
/// stores nothing; its caller uses the winner.
#[derive(Default)]
pub struct MemClientRegistry {
    by_issuer: Mutex<BTreeMap<Url, Issuer>>,
}

/// One issuer's clients, oldest first; the last one is current.
struct Issuer {
    clients: Vec<OAuthClient>,
}

impl Issuer {
    fn current(&self) -> Option<&OAuthClient> {
        self.clients.last()
    }
}

impl MemClientRegistry {
    /// No clients.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every client registered at `issuer`, oldest first, for assertions.
    pub fn all(&self, issuer: &Url) -> Vec<OAuthClient> {
        self.by_issuer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(issuer)
            .map(|i| i.clients.clone())
            .unwrap_or_default()
    }

    /// Makes `client` current at `issuer`, keeping every earlier client
    /// readable with `get` (grants made on them still refresh with them). A
    /// client already stored under the same ID is replaced by this one. For
    /// tests of grants on replaced clients; the port itself only adds the first.
    pub fn replace(&self, issuer: &Url, client: OAuthClient) {
        let mut by_issuer = self
            .by_issuer
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let entry = by_issuer.entry(issuer.clone()).or_insert_with(|| Issuer {
            clients: Vec::new(),
        });
        entry.clients.retain(|c| c.id != client.id);
        entry.clients.push(client);
    }
}

#[async_trait]
impl ClientRegistry for MemClientRegistry {
    async fn current(&self, issuer: &Url) -> Result<Option<OAuthClient>> {
        Ok(self
            .by_issuer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(issuer)
            .and_then(Issuer::current)
            .cloned())
    }

    async fn get(&self, issuer: &Url, id: &ClientId) -> Result<Option<OAuthClient>> {
        Ok(self
            .by_issuer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(issuer)
            .and_then(|i| i.clients.iter().find(|c| &c.id == id))
            .cloned())
    }

    async fn put_if_absent(&self, issuer: &Url, client: OAuthClient) -> Result<OAuthClient> {
        let mut by_issuer = self
            .by_issuer
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let entry = by_issuer.entry(issuer.clone()).or_insert_with(|| Issuer {
            clients: Vec::new(),
        });
        if let Some(current) = entry.current() {
            return Ok(current.clone());
        }
        entry.clients.push(client.clone());
        Ok(client)
    }
}

#[cfg(test)]
mod test;
