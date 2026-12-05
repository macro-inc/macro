//! Per-user rollout for human admission, independent of vault maintenance.
use async_trait::async_trait;
use passwords_core::{
    agent::ports::AgentAvailability,
    models::{Actor, Error},
    ports::Availability,
};
use {
    feature_flags_core::FeatureFlags, feature_flags_core::FlagSnapshot,
    feature_flags_core::FlagValue,
};

/// Per-user rollout key shared with the web registry.
pub const PASSWORDS_FLAG: &str = "enable-passwords-v1";
/// The agent teammates product flag: agent routes require it with
/// `PASSWORDS_FLAG`. There is no separate agent vault flag.
pub use agent_credentials::AGENT_TEAMMATES_FLAG;

/// Human admission backed by the shared strict feature-flag transport.
pub struct PasswordAvailability<F> {
    /// Shared evaluator; load failures deny vault access.
    pub flags: F,
    /// True only when the complete explicit provider configuration is present.
    pub provider_configured: bool,
}
#[async_trait]
impl<F: FeatureFlags> Availability for PasswordAvailability<F> {
    #[tracing::instrument(skip_all, err, name = "passwords.admission.flags")]
    async fn require_enabled(&self, actor: &Actor) -> Result<(), Error> {
        let flags = self
            .flags
            .load(&actor.user_id)
            .await
            .map_err(|_| Error::Unavailable)?;
        if !flags.is_enabled(PASSWORDS_FLAG) {
            return Err(Error::NotFound);
        }
        self.require_provider()
    }
    fn require_provider(&self) -> Result<(), Error> {
        if !self.provider_configured {
            return Err(Error::Unavailable);
        }
        Ok(())
    }
}

fn agent_vault(flags: &FlagSnapshot) -> bool {
    flags.is_enabled(AGENT_TEAMMATES_FLAG) && flags.is_enabled(PASSWORDS_FLAG)
}

#[async_trait]
impl<F: FeatureFlags> AgentAvailability for PasswordAvailability<F> {
    #[tracing::instrument(skip_all, name = "passwords.agent.admission.flags")]
    async fn agent_vault_enabled(&self, user: &macro_user_id::user_id::MacroUserIdStr<'_>) -> bool {
        // Only `user`'s snapshot: on agent routes the agent's responsible
        // human. Off, missing or failed evaluation is disabled.
        self.flags
            .load(user)
            .await
            .is_ok_and(|flags| agent_vault(&flags))
    }
    fn provider_configured(&self) -> bool {
        self.provider_configured
    }
}

/// Explicit local-only development snapshot, selected at the composition root.
pub struct LocalPasswordsFlags;
impl FeatureFlags for LocalPasswordsFlags {
    async fn load(
        &self,
        _: &macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> Result<FlagSnapshot, rootcause::Report> {
        Ok(FlagSnapshot::new([
            (PASSWORDS_FLAG.into(), FlagValue::Boolean(true)),
            (AGENT_TEAMMATES_FLAG.into(), FlagValue::Boolean(true)),
        ]))
    }
}
#[cfg(test)]
mod test;

#[cfg(test)]
mod lifecycle_test;
