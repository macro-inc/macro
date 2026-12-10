//! Agent teammates' email mailboxes through email_service's internal gRPC
//! API: made when an agent is, and deleted when an agent is removed or its
//! account deleted. Team admins read them through
//! `team_agents_outbound::email_service_mail`.

use email_service_rpc::client::EmailRpcClient;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use team_agents_core::{models::TeamAgentError, ports::AgentMailboxes};

#[cfg(test)]
mod test;

/// Makes and deletes agent mailboxes through email_service.
#[derive(Clone)]
pub struct EmailServiceAgentMailboxes<Mailboxes = EmailRpcClient> {
    mailboxes: Mailboxes,
}

impl<Mailboxes: email_service_rpc::AgentMailboxes> EmailServiceAgentMailboxes<Mailboxes> {
    /// Make and delete through `mailboxes`, the process's email service
    /// client.
    pub fn new(mailboxes: Mailboxes) -> Self {
        Self { mailboxes }
    }

    /// Make the agent's mailbox now. Safe to repeat.
    #[tracing::instrument(name = "agent_mailbox.provision_request", skip_all, err)]
    pub async fn provision(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Report> {
        self.mailboxes
            .provision(agent.clone().into_owned())
            .await
            .map_err(|error| Report::new(error).into_dynamic())
    }

    /// Delete the agent's mailbox and its mail. Safe to repeat; an agent
    /// without one is success.
    #[tracing::instrument(name = "agent_mailbox.release_request", skip_all, err)]
    pub async fn release(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Report> {
        self.mailboxes
            .release(agent.clone().into_owned())
            .await
            .map_err(|error| Report::new(error).into_dynamic())
    }
}

impl<Mailboxes: email_service_rpc::AgentMailboxes> AgentMailboxes
    for EmailServiceAgentMailboxes<Mailboxes>
{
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
