//! A provisioner that is never reachable, for tests that never set a vault up.
use async_trait::async_trait;
use passwords_core::{
    models::TeamId,
    ports::{Provisioned, SetupError, VaultSetup},
};

/// Every provision is `Unavailable`, so a team's first write leaves its
/// setup `setting_up`. Deployed DSS always composes
/// [`super::OpenBaoVaultSetup`].
pub struct NoVaultSetup;
#[async_trait]
impl VaultSetup for NoVaultSetup {
    async fn provision(
        &self,
        _team: TeamId,
        _deadline: std::time::Duration,
    ) -> Result<Provisioned, SetupError> {
        Err(SetupError::Unavailable)
    }
    async fn namespace_exists(&self, _team: TeamId) -> Result<bool, SetupError> {
        Err(SetupError::Unavailable)
    }
}
