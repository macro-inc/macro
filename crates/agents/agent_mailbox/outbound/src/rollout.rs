//! The agent teammates rollout for an agent's mailbox: its creator's
//! `enable-agent-teammates`, read through `agent_credentials`.

use agent_credentials::AgentCreators;
use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;

use agent_mailbox_core::ports::TeammatesRollout;

/// [`TeammatesRollout`] from the agent's creator (or its team's owner once
/// the creator is gone), failing closed. `None` flags mean off.
pub struct CreatorRollout<Creators, Flags> {
    creators: Creators,
    flags: Option<Flags>,
}

impl<Creators, Flags> CreatorRollout<Creators, Flags> {
    /// Read `flags` for the person `creators` names.
    pub fn new(creators: Creators, flags: Option<Flags>) -> Self {
        Self { creators, flags }
    }
}

impl<Creators, Flags> TeammatesRollout for CreatorRollout<Creators, Flags>
where
    Creators: AgentCreators + 'static,
    Flags: FeatureFlags + 'static,
{
    async fn enabled(&self, agent: &MacroUserIdStr<'_>) -> bool {
        agent_credentials::agent_teammates_enabled(&self.creators, self.flags.as_ref(), agent).await
    }
}
