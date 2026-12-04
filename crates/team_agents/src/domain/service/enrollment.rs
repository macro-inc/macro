//! The agent part of a computer's enrollment: the agent's credentials and
//! environment, issued for a new guest or redelivered to a running one.

use super::*;

/// What issuing does to the agent's earlier API keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EarlierKeys {
    /// A new guest: they stop working at once, so a lost earlier guest can
    /// no longer act as the agent.
    Revoked,
    /// The running guest's redelivery: they keep working until the agent
    /// reports online with the new key, so an environment that never
    /// reaches the agent locks it out of nothing but its repository and
    /// browser network, whose single credentials are replaced at once.
    KeptUntilOnline,
}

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
    /// The agent's enrollment for `computer_id`, or `None` when it runs no
    /// agent (or none may run: released, or the rollout off).
    pub(super) async fn issue(
        &self,
        computer_id: ComputerId,
        generation: EnrollmentGeneration,
        earlier_keys: EarlierKeys,
    ) -> Result<Option<AgentEnrollment>, AgentEnrollmentError> {
        let Some(agent) = self
            .computers
            .agent_of(computer_id)
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "could not read the computer's agent");
                AgentEnrollmentError::IssuanceFailed
            })?
        else {
            return Ok(None);
        };
        tracing::Span::current().record(
            "agent_user_id",
            tracing::field::display(agent_credentials::telemetry_id(agent.as_ref())),
        );
        let record = self
            .repository
            .get(&agent)
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "could not read the agent");
                AgentEnrollmentError::IssuanceFailed
            })?
            .ok_or(AgentEnrollmentError::NotFound)?;

        // A computer being removed may still redial before the seat goes: no
        // fresh key or repository for it, or they would outlive the release.
        let state = self
            .computers
            .state(record.team_id, computer_id)
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "could not read the computer's state");
                AgentEnrollmentError::IssuanceFailed
            })?;
        if state == ComputerState::Released {
            tracing::info!("the computer is released; enrolling without its agent");
            return Ok(None);
        }
        // A redelivery is for a guest that runs its agent: one recreated or
        // still in its first start meanwhile gets its environment from that
        // start, whose key a redelivered one would race.
        if earlier_keys == EarlierKeys::KeptUntilOnline && state != ComputerState::Ready {
            tracing::info!(
                ?state,
                "the computer isn't running its agent; nothing redelivered"
            );
            return Ok(None);
        }

        // With the rollout off for the agent's creator (as its brain checks
        // it), the computer enrolls as a plain one: no fresh key or repo
        // token, no agent environment, so the agent doesn't start.
        if !agent_credentials::agent_teammates_enabled(&self.creators, self.flags.as_ref(), &agent)
            .await
        {
            tracing::warn!(
                "agent teammates are off for this agent (its creator's rollout); enrolling without it"
            );
            return Ok(None);
        }

        // Everything that can fail without changing a credential comes
        // first, so a failure here rotates nothing.
        let addresses = self.environment.environment().map_err(|error| {
            tracing::error!(error = ?error, "could not resolve the agent's addresses");
            AgentEnrollmentError::IssuanceFailed
        })?;

        // Every issue gets a fresh key. A new guest's replaces the previous
        // ones at once, so a lost earlier guest can no longer act as the
        // agent; a redelivery's retires them only once the agent reports
        // online with it (`agent_online`).
        let api_key = match earlier_keys {
            EarlierKeys::Revoked => self.api_keys.mint(&agent).await,
            EarlierKeys::KeptUntilOnline => self.api_keys.mint_alongside(&agent).await,
        }
        .map_err(|error| {
            tracing::error!(error = ?error, "could not mint the agent's API key");
            AgentEnrollmentError::IssuanceFailed
        })?;
        // The computer's own credential for its browser network, which the
        // agent never sees; it replaces the last guest's.
        let browser_network_key = BrowserNetworkKey::mint();
        self.repository
            .set_browser_network_key(&agent, Some(browser_network_key.hash()))
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "could not store the computer's browser network key");
                AgentEnrollmentError::IssuanceFailed
            })?;
        let repo = self
            .repos
            .create(&agent, record.team_id, &record.persona_seed)
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "could not prepare the agent's repository");
                AgentEnrollmentError::IssuanceFailed
            })?;

        // A release while these were issued (the agent removed, or a second
        // failed first start) may have revoked the agent's credentials
        // before they existed, and deleted its repository before the create
        // above made it again: revoke the key again and delete the
        // repository, as removing the agent and taking it back both do.
        // Never create it to void the token: that brings back a repository
        // a removal deleted.
        if self.released(record.team_id, computer_id).await? {
            tracing::info!("the computer was released while issuing; revoking what was issued");
            self.api_keys.revoke_all(&agent).await.map_err(|error| {
                tracing::error!(error = ?error, "could not revoke a released computer's agent key");
                AgentEnrollmentError::IssuanceFailed
            })?;
            self.repository
                .set_browser_network_key(&agent, None)
                .await
                .map_err(|error| {
                    tracing::error!(error = ?error, "could not revoke a released computer's browser network key");
                    AgentEnrollmentError::IssuanceFailed
                })?;
            self.repos.delete(&agent).await.map_err(|error| {
                tracing::error!(error = ?error, "could not delete a released computer's repository");
                AgentEnrollmentError::IssuanceFailed
            })?;
            return Ok(None);
        }

        let mut values = BTreeMap::new();
        for (key, value) in addresses {
            env_entry(&mut values, key, value)?;
        }
        env_entry(&mut values, env_keys::API_KEY, api_key.expose().to_owned())?;
        env_entry(
            &mut values,
            env_keys::ANTHROPIC_AUTH_TOKEN,
            api_key.expose().to_owned(),
        )?;
        env_entry(
            &mut values,
            env_keys::AGENT_USER_ID,
            agent.as_ref().to_owned(),
        )?;
        env_entry(
            &mut values,
            env_keys::AGENT_NAME,
            record.persona_seed.name.clone(),
        )?;
        env_entry(&mut values, env_keys::TEAM_ID, record.team_id.to_string())?;
        env_entry(&mut values, env_keys::COMPUTER_ID, computer_id.to_string())?;
        env_entry(&mut values, env_keys::REPO_URL, repo.url)?;
        env_entry(
            &mut values,
            env_keys::REPO_TOKEN,
            repo.token.expose().to_owned(),
        )?;
        let env = AgentEnv::new(values).map_err(|_| AgentEnrollmentError::IssuanceFailed)?;
        tracing::info!(
            generation = generation.get(),
            ?earlier_keys,
            "issued agent enrollment"
        );

        Ok(Some(AgentEnrollment {
            agent_user_id: agent,
            env,
            // Beside the environment, never in it: an older harness forwards
            // the environment whole, which an older image hands the agent.
            browser_network_key: Some(AgentSecret::new(browser_network_key.expose().to_owned())),
        }))
    }
}
