//! Teammates' teams and people's roles on them, as their owners answer:
//! `crates/team_agents` for which team a teammate is on, entity access for
//! a person's team and role.

use std::sync::Arc;

use entity_access::domain::{models::TeamRole, ports::EntityAccessService};
use macro_user_id::user_id::MacroUserIdStr;
use team_agents::{
    domain::ports::TeamAgentRepository, outbound::pg_team_agents_repo::PgTeamAgentsRepo,
};
use teammate_billing::domain::{models::TeamStanding, ports::Teams};
use teammate_work_log::domain::ports::TeamMembership;
use uuid::Uuid;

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
}

impl Teams for HarnessTeams {
    async fn team_of(&self, agent: &MacroUserIdStr<'_>) -> Result<Option<Uuid>, rootcause::Report> {
        HarnessTeams::team_of(self, agent).await
    }

    async fn standing(
        &self,
        person: &MacroUserIdStr<'_>,
        team_id: Uuid,
    ) -> Result<Option<TeamStanding>, rootcause::Report> {
        Ok(self.role_on(person, team_id).await?.map(|role| match role {
            TeamRole::Owner | TeamRole::Admin => TeamStanding::Admin,
            TeamRole::Member => TeamStanding::Member,
        }))
    }

    async fn teammates_of(
        &self,
        team_id: Uuid,
    ) -> Result<Vec<MacroUserIdStr<'static>>, rootcause::Report> {
        Ok(self
            .agents
            .list_for_team(team_id)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())?
            .into_iter()
            .map(|agent| agent.user_id)
            .collect())
    }
}
