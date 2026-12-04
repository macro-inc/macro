//! Removing an agent teammate: everything it holds goes but its account,
//! each step idempotent and the seat last, for an admin, an operator
//! finishing a removal left half done, and a failed invite taken back.

use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::*;

impl<
    Repository,
    Membership,
    ApiKeys,
    Repos,
    Computer,
    Creators,
    Flags,
    Notices,
    Mailboxes,
    Connections,
>
    TeamAgentServiceImpl<
        Repository,
        Membership,
        ApiKeys,
        Repos,
        Computer,
        Creators,
        Flags,
        Notices,
        Mailboxes,
        Connections,
    >
where
    Repository: TeamAgentRepository,
    Membership: TeamMembership,
    ApiKeys: AgentApiKeys,
    Repos: AgentRepos,
    Computer: Computers,
    Notices: AgentReadyNotices,
    Creators: agent_credentials::AgentCreators + 'static,
    Flags: FeatureFlags + 'static,
    Mailboxes: AgentMailboxes,
    Connections: AgentConnections,
{
    /// An admin's removal of a seated agent of the receipt's team.
    pub(super) async fn remove(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        let team_id = team_id(&receipt)?;
        let record = self.team_record(&receipt, agent).await?;

        self.release_computer(team_id, &record.user_id).await?;
        self.release_holdings(&record.user_id).await?;
        self.membership
            .remove_agent(receipt, &record.user_id)
            .await?;
        self.remove_seat(&record.user_id).await
    }

    /// An operator finishing an agent's removal from `team_id`, seated or
    /// not. Without a seat, the agent must still have a computer bought on
    /// that team, so a mistyped team answers not found rather than releasing
    /// the agent's holdings and leaving its real membership.
    pub(super) async fn finish(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        // Only an agent account: a person is never removed this way.
        let is_agent = agent
            .as_ref()
            .rsplit_once('@')
            .is_some_and(|(_, domain)| domain.eq_ignore_ascii_case(AGENT_EMAIL_DOMAIN));
        if !is_agent {
            return Err(TeamAgentError::NotFound);
        }
        let record = self
            .repository
            .get(agent)
            .await
            .map_err(TeamAgentError::internal)?;
        tracing::Span::current().record("seated", record.is_some());
        match &record {
            Some(record) if record.team_id != team_id => return Err(TeamAgentError::NotFound),
            Some(_) => {}
            None => {
                if self
                    .computers
                    .computer_for_agent(team_id, agent)
                    .await?
                    .is_none()
                {
                    return Err(TeamAgentError::NotFound);
                }
            }
        }

        self.release_computer(team_id, agent).await?;
        self.release_holdings(agent).await?;
        // Nobody is left to name as the remover of an agent whose seat is
        // already gone; it leaves on its own account.
        let removed_by = record
            .and_then(|record| record.created_by)
            .unwrap_or_else(|| agent.clone().into_owned());
        self.membership
            .take_back_agent(team_id, agent, removed_by)
            .await?;
        self.remove_seat(agent).await
    }

    /// Delete the agent's email mailbox and its mail, best effort: removing
    /// the agent goes on if email_service fails, and the failure is on the
    /// span and in the log. A re-added agent gets a fresh mailbox.
    #[tracing::instrument(name = "team_agents.release_mailbox", skip_all, fields(outcome))]
    pub(super) async fn release_mailbox(&self, agent: &MacroUserIdStr<'_>) {
        let outcome = match self.mailboxes.release(agent).await {
            Ok(()) => "released",
            Err(error) => {
                tracing::warn!(error = ?error, "could not delete a removed agent's mailbox");
                "failed"
            }
        };
        tracing::Span::current().record("outcome", outcome);
    }

    /// Take back an agent whose computer was released after failing its
    /// first start, as removing it does but with no admin and no computer to
    /// release (the lifecycle released it). An agent already taken back, or
    /// on another team, is done.
    #[tracing::instrument(
        name = "team_agents.undo_invite",
        skip_all,
        fields(team_id = %team_id, agent_user_id = %agent_credentials::telemetry_id(agent.as_ref())),
        err
    )]
    pub async fn undo_invite(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        let Some(record) = self
            .repository
            .get(agent)
            .await
            .map_err(TeamAgentError::internal)?
            .filter(|record| record.team_id == team_id)
        else {
            return Ok(());
        };
        self.release_holdings(&record.user_id).await?;
        let removed_by = record
            .created_by
            .clone()
            .unwrap_or_else(|| record.user_id.clone());
        self.membership
            .take_back_agent(team_id, &record.user_id, removed_by)
            .await?;
        self.remove_seat(&record.user_id).await
    }

    /// Release the agent's computer on the team, if it has one; an already
    /// released one is done. First, so nothing keeps running as the agent;
    /// a purchase still confirming refuses here, before anything else.
    async fn release_computer(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        if let Some(computer_id) = self.computers.computer_for_agent(team_id, agent).await? {
            self.computers.release(team_id, computer_id).await?;
        }
        Ok(())
    }

    /// Everything a removed agent held but its account: its keys, its
    /// connections, its mailbox and its repository. Each is idempotent, so a
    /// removal that failed part way finishes when run again.
    async fn release_holdings(&self, agent: &MacroUserIdStr<'_>) -> Result<(), TeamAgentError> {
        self.api_keys.revoke_all(agent).await?;
        self.repository
            .set_browser_network_key(agent, None)
            .await
            .map_err(TeamAgentError::internal)?;
        // With its computer and keys gone the agent can add none back.
        // Before it leaves the team, so a failure leaves it listed and
        // removing it again finishes; its owner can't see them afterwards.
        self.connections.revoke_all(agent).await?;
        self.release_mailbox(agent).await;
        self.repos.delete(agent).await
    }

    /// Delete the agent's seat, last: until it goes the agent is listed and
    /// removing it again finishes. Deactivate, never delete: the account
    /// keeps what it owns (docs shared with the team, threads, routines).
    /// Without its seat nothing admits it as an agent.
    async fn remove_seat(&self, agent: &MacroUserIdStr<'_>) -> Result<(), TeamAgentError> {
        self.repository
            .remove_seat(agent)
            .await
            .map_err(TeamAgentError::internal)
    }
}
