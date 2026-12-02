//! Agent teammates' email mailboxes, deleted through email_service's internal
//! route when an agent is removed or its account deleted.

use std::time::Duration;

use macro_service_urls::EmailServiceUrl;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use team_agents::domain::{models::TeamAgentError, ports::AgentMailboxes};

use crate::outbound::internal_cleanup::InternalCleanup;

#[cfg(test)]
mod test;

/// How long one release may take: email_service deletes the provider mailbox
/// before it answers.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Deletes agent mailboxes through email_service.
#[derive(Clone)]
pub struct EmailServiceAgentMailboxes(InternalCleanup);

impl EmailServiceAgentMailboxes {
    /// A client for email_service at `base_url`, authenticated with the
    /// fleet-wide internal key.
    pub fn new(base_url: &EmailServiceUrl, internal_key: String) -> Result<Self, Report> {
        InternalCleanup::new(
            "email_service",
            base_url.as_str(),
            "agent-mailboxes",
            internal_key,
            REQUEST_TIMEOUT,
        )
        .map(Self)
    }

    /// Delete the agent's mailbox and its mail. Safe to repeat; an agent
    /// without one is success.
    #[tracing::instrument(name = "agent_mailbox.release_request", skip_all, err)]
    pub async fn release(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Report> {
        self.0.delete(agent).await
    }
}

impl AgentMailboxes for EmailServiceAgentMailboxes {
    async fn release(&self, agent: &MacroUserIdStr<'_>) -> Result<(), TeamAgentError> {
        EmailServiceAgentMailboxes::release(self, agent)
            .await
            .map_err(TeamAgentError::Internal)
    }
}
