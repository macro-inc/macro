//! An edit of an agent's name, picture and job description, by a team admin
//! or by the agent itself, checked as an invite's are. Macro shows the name
//! and picture from the agent's account, as it does a person's; the agent
//! itself reads its name and job from its repository, which the persona seed
//! creates.

use macro_user_id::user_id::MacroUserIdStr;

use super::*;
use crate::domain::models::{AgentPicture, TeamAgentProfileChange, TeamAgentRecord};

/// An edit's fields, checked as an invite's are (a voice is checked as it
/// is read). A portrait describes the
/// picture, so it comes only with one, and a new picture without one has no
/// look.
fn validate_change(request: UpdateTeamAgent) -> Result<TeamAgentProfileChange, TeamAgentError> {
    if request.name.is_none()
        && request.avatar_url.is_none()
        && request.job_description.is_none()
        && request.voice.is_none()
    {
        return Err(TeamAgentError::NothingToChange);
    }
    let picture = match (request.avatar_url, request.portrait) {
        (None, Some(_)) => return Err(TeamAgentError::PortraitWithoutPicture),
        (None, None) => None,
        (Some(url), portrait) => Some(AgentPicture {
            url: avatar_url(url)?,
            portrait: portrait.flatten(),
        }),
    };
    Ok(TeamAgentProfileChange {
        name: request
            .name
            .as_deref()
            .map(AgentName::try_new)
            .transpose()?,
        picture,
        job_description: request
            .job_description
            .as_deref()
            .map(profile_text)
            .transpose()?,
        voice: request.voice,
    })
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
    /// [`TeamAgentService::update`]: a team admin's edit of an agent on
    /// their team, under the admin's rollout.
    pub(super) async fn change_profile(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        request: UpdateTeamAgent,
    ) -> Result<TeamAgent, TeamAgentError> {
        self.ensure_enabled(&acting_user(&receipt)?).await?;
        let change = validate_change(request)?;
        let record = self.team_record(&receipt, agent).await?;
        self.apply_profile_change(&receipt, record, change).await
    }

    /// [`TeamAgentService::update_own`]: the calling agent's edit of itself.
    /// Only its own record is reachable: the acting user must be an agent of
    /// the receipt's team, and the rollout is its creator's, as for its
    /// online report.
    pub(super) async fn change_own_profile(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
        request: UpdateTeamAgent,
    ) -> Result<TeamAgent, TeamAgentError> {
        let agent = acting_user(&receipt)?;
        let record = self.team_record(&receipt, &agent).await?;
        tracing::Span::current().record(
            "agent_user_id",
            tracing::field::display(agent_credentials::telemetry_id(agent.as_ref())),
        );
        if !agent_credentials::agent_teammates_enabled(&self.creators, self.flags.as_ref(), &agent)
            .await
        {
            return Err(TeamAgentError::NotEnabled);
        }
        let change = validate_change(request)?;
        self.apply_profile_change(&receipt, record, change).await
    }

    /// An authorized, checked change: the account and seed first, in one
    /// transaction, so Macro shows the change at once and an agent whose
    /// repository doesn't exist yet gets it from the seed; then the picture
    /// event; then the repository (name, job, then voice). A failed
    /// repository commit fails the
    /// request with the rest saved, and a retry commits it (an unchanged
    /// file commits nothing).
    async fn apply_profile_change<Permission: RequiredPermission>(
        &self,
        receipt: &EntityAccessReceipt<Permission>,
        record: TeamAgentRecord,
        change: TeamAgentProfileChange,
    ) -> Result<TeamAgent, TeamAgentError> {
        let updated = self
            .repository
            .update_profile(&record.user_id, record.team_id, &change)
            .await
            .map_err(TeamAgentError::internal)?;
        if !updated {
            return Err(TeamAgentError::NotFound);
        }

        if let Some(picture) = &change.picture {
            self.picture_events
                .picture_changed(&record.user_id, picture.url.as_deref());
        }

        if change.name.is_some() || change.job_description.is_some() {
            self.repos
                .set_profile(
                    &record.user_id,
                    record.team_id,
                    change.name.as_ref().map(AgentName::as_str),
                    change.job_description.as_deref(),
                )
                .await?;
        }

        // The voice a call reads at join, from the repository's main.
        if let Some(voice) = &change.voice {
            self.repos
                .set_voice(&record.user_id, record.team_id, voice)
                .await?;
        }

        let record = self.team_record(receipt, &record.user_id).await?;
        self.team_agent(record).await
    }
}
