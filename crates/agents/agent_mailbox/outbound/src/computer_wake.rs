//! Waking an agent teammate's hibernated computer for received mail, through
//! the agent harness service's wake route.

use computer_wake_client::{ComputerWakeClient, WakeCause, WakeError};
use macro_user_id::user_id::MacroUserIdStr;

use agent_mailbox_core::ports::AgentWakes;

#[cfg(test)]
mod test;

/// [`AgentWakes`] over the harness's wake route.
pub struct ComputerWakes {
    client: ComputerWakeClient,
}

impl ComputerWakes {
    /// Wake through `client`.
    pub fn new(client: ComputerWakeClient) -> Self {
        Self { client }
    }
}

impl AgentWakes for ComputerWakes {
    type Err = WakeError;

    /// Every answer counts as done: an awake computer, one restored, one
    /// waiting for room on its host (the operator wakes it then), and an
    /// account with no computer of its own.
    async fn wake(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        let outcome = self
            .client
            .wake_agent(agent, WakeCause::MailReceived)
            .await?;
        tracing::debug!(outcome = ?outcome, "asked to wake an agent's computer for mail");
        Ok(())
    }
}
