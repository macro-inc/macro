//! Storage representation of the CRM governance threshold.

use crm_core::model::CrmPermissionRole as DomainCrmPermissionRole;

#[derive(Debug, sqlx::Type)]
#[sqlx(type_name = "team_role", rename_all = "lowercase")]
pub(super) enum CrmPermissionRole {
    Admin,
    Owner,
}

impl From<CrmPermissionRole> for DomainCrmPermissionRole {
    fn from(value: CrmPermissionRole) -> Self {
        match value {
            CrmPermissionRole::Admin => Self::Admin,
            CrmPermissionRole::Owner => Self::Owner,
        }
    }
}

impl From<DomainCrmPermissionRole> for CrmPermissionRole {
    fn from(value: DomainCrmPermissionRole) -> Self {
        match value {
            DomainCrmPermissionRole::Admin => Self::Admin,
            DomainCrmPermissionRole::Owner => Self::Owner,
        }
    }
}
