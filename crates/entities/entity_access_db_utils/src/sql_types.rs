use permissions_types::share_permission::access_level::AccessLevel as DomainAccessLevel;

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

use permissions_types::sharing::SharingTeamRole as DomainSharingTeamRole;

#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(type_name = "team_role", rename_all = "lowercase")]
pub(crate) enum SharingTeamRole {
    Member,
    Admin,
    Owner,
}

impl From<SharingTeamRole> for DomainSharingTeamRole {
    fn from(value: SharingTeamRole) -> Self {
        match value {
            SharingTeamRole::Member => Self::Member,
            SharingTeamRole::Admin => Self::Admin,
            SharingTeamRole::Owner => Self::Owner,
        }
    }
}

impl From<DomainSharingTeamRole> for SharingTeamRole {
    fn from(value: DomainSharingTeamRole) -> Self {
        match value {
            DomainSharingTeamRole::Member => Self::Member,
            DomainSharingTeamRole::Admin => Self::Admin,
            DomainSharingTeamRole::Owner => Self::Owner,
        }
    }
}

#[cfg(test)]
mod test;
