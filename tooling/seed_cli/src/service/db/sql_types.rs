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
