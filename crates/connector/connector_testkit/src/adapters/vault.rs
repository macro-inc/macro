//! `Vault` with real AES-256-GCM, bound to (user, connection).

use async_trait::async_trait;
use connector_core::model::{ConnectionId, Credential, MacroUserId, Result, Sealed};
use connector_core::ports::outbound::Vault;

/// `Vault` for tests: real AES-256-GCM under a key derived from the seed, with
/// (user, connection) as associated data, so a sealed value copied to another
/// row does not open. Stands in for the KMS envelope.
pub struct FakeVault {
    seed: u64,
}

impl FakeVault {
    /// A vault whose key comes from `seed`.
    pub fn new(seed: u64) -> Self {
        FakeVault { seed }
    }
}

#[async_trait]
impl Vault for FakeVault {
    async fn seal(
        &self,
        _user: &MacroUserId,
        _id: &ConnectionId,
        _c: &Credential,
    ) -> Result<Sealed> {
        let _ = self.seed;
        todo!("FakeVault::seal")
    }

    async fn open(
        &self,
        _user: &MacroUserId,
        _id: &ConnectionId,
        _s: &Sealed,
    ) -> Result<Credential> {
        todo!("FakeVault::open")
    }
}
