//! Carrying Connect's DCR registrations into the new `ClientRegistry`.
//!
//! The port only adds a first client per issuer (`put_if_absent`, which makes
//! it current). The job must also add clients that stay behind the current
//! one (replaced registrations, and per-customer ones whose redirect URI new
//! consents don't use), so it writes through [`ClientImport`].

use async_trait::async_trait;
use connector_core::model::{OAuthClient, Result};
use connector_outbound::postgres::PgClientRegistry;
use url::Url;

/// Adds a client at an issuer outside the port. `#[async_trait]` because the
/// job holds it as `Arc<dyn ClientImport>`.
#[async_trait]
pub trait ClientImport: Send + Sync {
    /// Stores `client` at `issuer`, readable with `ClientRegistry::get`. With
    /// `current`, it becomes the client new grants use; without, the current
    /// one stays as it is.
    async fn add(&self, issuer: &Url, client: OAuthClient, current: bool) -> Result<()>;
}

/// `replace` makes a client current; `add_replaced` stores one behind the
/// current client (or with none current), never changing which is current.
#[async_trait]
impl ClientImport for PgClientRegistry {
    async fn add(&self, issuer: &Url, client: OAuthClient, current: bool) -> Result<()> {
        if current {
            PgClientRegistry::replace(self, issuer, client).await
        } else {
            PgClientRegistry::add_replaced(self, issuer, client).await
        }
    }
}
