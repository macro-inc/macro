//! Database representations owned by the Postgres adapter.

#[cfg(test)]
mod test;

/// Keep the identifier and SQL attributes unchanged so query override aliases
/// retain their SQL text and offline cache identity.
#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(type_name = "\"team_role\"", rename_all = "lowercase")]
pub(crate) enum TeamRole {
    Member,
    Admin,
    Owner,
}

impl From<TeamRole> for entity_access_core::models::TeamRole {
    fn from(role: TeamRole) -> Self {
        match role {
            TeamRole::Member => Self::Member,
            TeamRole::Admin => Self::Admin,
            TeamRole::Owner => Self::Owner,
        }
    }
}

impl From<entity_access_core::models::TeamRole> for TeamRole {
    fn from(role: entity_access_core::models::TeamRole) -> Self {
        match role {
            entity_access_core::models::TeamRole::Member => Self::Member,
            entity_access_core::models::TeamRole::Admin => Self::Admin,
            entity_access_core::models::TeamRole::Owner => Self::Owner,
        }
    }
}
