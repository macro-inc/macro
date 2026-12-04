//! Agent teammates' email mailboxes through email_service's internal routes:
//! made when an agent is, and deleted when an agent is removed or its account
//! deleted. Team admins read them through
//! `team_agents::outbound::email_service_mail`.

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

/// Makes and deletes agent mailboxes through email_service.
#[derive(Clone)]
pub struct EmailServiceAgentMailboxes {
    cleanup: InternalCleanup,
}

impl EmailServiceAgentMailboxes {
    /// A client for email_service at `base_url`, authenticated with the
    /// fleet-wide internal key.
    pub fn new(base_url: &EmailServiceUrl, internal_key: String) -> Result<Self, Report> {
        Ok(Self {
            cleanup: InternalCleanup::new(
                "email_service",
                base_url.as_str(),
                "agent-mailboxes",
                internal_key,
                REQUEST_TIMEOUT,
            )?,
        })
    }

    /// Make the agent's mailbox now. Safe to repeat.
    #[tracing::instrument(name = "agent_mailbox.provision_request", skip_all, err)]
    pub async fn provision(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Report> {
        self.cleanup.put(agent).await
    }

    /// Delete the agent's mailbox and its mail. Safe to repeat; an agent
    /// without one is success.
    #[tracing::instrument(name = "agent_mailbox.release_request", skip_all, err)]
    pub async fn release(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Report> {
        self.cleanup.delete(agent).await
    }
}

impl AgentMailboxes for EmailServiceAgentMailboxes {
    async fn provision(&self, agent: &MacroUserIdStr<'_>) -> Result<(), TeamAgentError> {
        EmailServiceAgentMailboxes::provision(self, agent)
            .await
            .map_err(TeamAgentError::Internal)
    }

    async fn release(&self, agent: &MacroUserIdStr<'_>) -> Result<(), TeamAgentError> {
        EmailServiceAgentMailboxes::release(self, agent)
            .await
            .map_err(TeamAgentError::Internal)
    }
}
