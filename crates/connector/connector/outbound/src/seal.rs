//! Sealing small values at rest that aren't a user's credential (a session's
//! `FlowState`, a DCR client's secret). The Postgres repositories take a
//! `Sealer`; the binary builds one from a key in the service's secret.

use async_trait::async_trait;
use connector_core::model::Result;

/// Authenticated encryption bound to `aad`: a value sealed under one `aad`
/// doesn't open under another, so a sealed column copied to another row fails.
#[async_trait]
pub trait Sealer: Send + Sync {
    async fn seal(&self, aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>>;
    /// A tampered value, a wrong `aad` or an unknown key is `Unavailable`
    /// (never a panic).
    async fn open(&self, aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>>;
}
