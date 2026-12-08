//! Team membership through the teams domain service.

use std::sync::Arc;

use entity_access_core::models::{AdminTeamRole, EntityAccessReceipt, MemberTeamRole};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use teams_core::model::RemoveUserFromTeamError;
use teams_core::team_repo::TeamService;

use team_agents_core::models::TeamAgentError;
use team_agents_core::owner_time_zone::TeamOwners;
use team_agents_core::ports::TeamMembership;

/// Adds agents to teams with the teams service.
pub struct TeamsMembership<Teams> {
    teams: Arc<Teams>,
}

impl<Teams> TeamsMembership<Teams> {
    /// Wrap the teams service.
    pub fn new(teams: Arc<Teams>) -> Self {
        Self { teams }
    }
}

impl<Teams: TeamService<stripe_sdk_types::StripeSdk>> TeamMembership for TeamsMembership<Teams> {
    #[tracing::instrument(name = "team_agents.membership.add_agent", skip_all, err)]
    async fn add_agent(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        self.teams
            .add_team_agent(receipt, agent)
            .await
            .map(|_member| ())
            .map_err(TeamAgentError::internal)
    }

    #[tracing::instrument(name = "team_agents.membership.undo_add_agent", skip_all, err)]
    async fn undo_add_agent(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        match self.teams.undo_team_agent_join(receipt, agent).await {
            Ok(()) | Err(RemoveUserFromTeamError::UserNotInTeam) => Ok(()),
            Err(error) => Err(TeamAgentError::internal(error)),
        }
    }

    async fn remove_agent(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        match self.teams.remove_team_agent(receipt, agent).await {
            Ok(()) | Err(RemoveUserFromTeamError::UserNotInTeam) => Ok(()),
            Err(error) => Err(TeamAgentError::internal(error)),
        }
    }

    async fn take_back_agent(
        &self,
        team_id: uuid::Uuid,
        agent: &MacroUserIdStr<'_>,
        removed_by: MacroUserIdStr<'static>,
    ) -> Result<(), TeamAgentError> {
        match self
            .teams
            .take_back_team_agent(team_id, agent, removed_by)
            .await
        {
            Ok(()) | Err(RemoveUserFromTeamError::UserNotInTeam) => Ok(()),
            Err(error) => Err(TeamAgentError::internal(error)),
        }
    }
}

impl<Teams: TeamService<stripe_sdk_types::StripeSdk>> TeamOwners for TeamsMembership<Teams> {
    #[tracing::instrument(name = "team_agents.membership.team_owner", skip_all, err)]
    async fn team_owner(
        &self,
        receipt: &EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<MacroUserIdStr<'static>, TeamAgentError> {
        let team = self
            .teams
            .get_team(receipt.clone())
            .await
            .map_err(TeamAgentError::internal)?;
        MacroUserIdStr::parse_from_str(team.team.owner_id())
            .map(MacroUserIdStr::into_owned)
            .map_err(|_| {
                TeamAgentError::Internal(rootcause::report!("a team's owner id is malformed"))
            })
    }
}
