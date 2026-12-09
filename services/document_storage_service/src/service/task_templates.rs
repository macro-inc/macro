//! Compose task templates with primary-backed Teams membership and roles.
use entity_templates::policy::{Membership, TeamAccess};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;
use {task_templates_core::Service, task_templates_outbound::PgTaskTemplates};
use {
    teams_core::model::TeamError, teams_core::model::TeamRole,
    teams_core::team_repo::TeamRepository, teams_outbound::team_repo::TeamRepositoryImpl,
};

pub struct TeamsMembership(TeamRepositoryImpl);

impl Membership for TeamsMembership {
    type Err = TeamError;
    async fn access(&self, user: &str, team: Uuid) -> Result<Option<TeamAccess>, Self::Err> {
        let user = MacroUserIdStr::parse_from_str(user)
            .map_err(|error| TeamError::BadRequest(error.to_string()))?;
        Ok(self
            .0
            .get_team_role(&team, &user)
            .await?
            .map(|role| match role {
                TeamRole::Member => TeamAccess::Member,
                TeamRole::Admin | TeamRole::Owner => TeamAccess::Admin,
            }))
    }
}

pub fn membership(pool: sqlx::PgPool) -> TeamsMembership {
    TeamsMembership(TeamRepositoryImpl::new(pool))
}

pub fn service(pool: sqlx::PgPool) -> Service<PgTaskTemplates, TeamsMembership> {
    Service::new(PgTaskTemplates(pool.clone()), membership(pool))
}
