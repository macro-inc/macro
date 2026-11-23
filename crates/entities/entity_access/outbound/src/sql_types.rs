//! Database representations owned by the Postgres adapter.

use entity_access_core::models::AccessLevel as DomainAccessLevel;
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

#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(type_name = "\"AccessLevel\"", rename_all = "lowercase")]
pub(crate) enum AccessLevel {
    View,
    Comment,
    Edit,
    Owner,
}

impl From<AccessLevel> for DomainAccessLevel {
    fn from(value: AccessLevel) -> Self {
        match value {
            AccessLevel::View => Self::View,
            AccessLevel::Comment => Self::Comment,
            AccessLevel::Edit => Self::Edit,
            AccessLevel::Owner => Self::Owner,
        }
    }
}

impl From<DomainAccessLevel> for AccessLevel {
    fn from(value: DomainAccessLevel) -> Self {
        match value {
            DomainAccessLevel::View => Self::View,
            DomainAccessLevel::Comment => Self::Comment,
            DomainAccessLevel::Edit => Self::Edit,
            DomainAccessLevel::Owner => Self::Owner,
        }
    }
}
