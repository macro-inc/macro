//! Teammates' teams and people's roles on them, as their owners answer:
//! `crates/ai/teammates/team_agents` for which team a teammate is on, entity access for
//! a person's team and role.

use std::sync::Arc;

use macro_user_id::user_id::MacroUserIdStr;
use teammate_work_log_core::ports::TeamMembership;
use uuid::Uuid;
use {entity_access_core::models::TeamRole, entity_access_core::ports::EntityAccessService};
use {
    team_agents_core::ports::TeamAgentRepository,
    team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo,
};

use super::Access;

/// Teams through their owning crates.
#[derive(Clone)]
pub(crate) struct HarnessTeams {
    access: Arc<Access>,
    agents: PgTeamAgentsRepo,
}

impl HarnessTeams {
    /// Teams on the harness's pool and entity access.
    pub(crate) fn new(pool: sqlx::PgPool, access: Arc<Access>) -> Self {
        Self {
            access,
            agents: PgTeamAgentsRepo::new(pool),
        }
    }

    /// The team the teammate is on, when the account is a teammate.
    pub(crate) async fn team_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<Uuid>, rootcause::Report> {
        Ok(self
            .agents
            .get(agent)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())?
            .map(|agent| agent.team_id))
    }

    /// The person's role on `team`, when they are on it.
    pub(crate) async fn role_on(
        &self,
        person: &MacroUserIdStr<'_>,
        team: Uuid,
    ) -> Result<Option<TeamRole>, rootcause::Report> {
        Ok(self
            .access
            .get_user_team(&person.0)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())?
            .filter(|membership| membership.team_id == team)
            .map(|membership| membership.role))
    }
}

impl TeamMembership for HarnessTeams {
    async fn shared_team(
        &self,
        agent: &MacroUserIdStr<'_>,
        reader: &MacroUserIdStr<'_>,
    ) -> Result<Option<Uuid>, rootcause::Report> {
        let Some(team) = self.team_of(agent).await? else {
            return Ok(None);
        };
        Ok(self.role_on(reader, team).await?.map(|_| team))
    }

    async fn is_teammate(&self, user: &MacroUserIdStr<'_>) -> Result<bool, rootcause::Report> {
        Ok(self.team_of(user).await?.is_some())
    }
}
