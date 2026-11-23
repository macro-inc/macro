//! Adapter-private codecs for the existing public permission enums.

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

use std::str::FromStr;

use permissions_types::share_permission::LinkShare as DomainLinkShare;
use sqlx::{Decode, Postgres, Type};

#[derive(Debug, Clone, Copy)]
pub(crate) enum LinkShare {
    Public,
    Team,
}

impl Type<Postgres> for LinkShare {
    fn type_info() -> sqlx::postgres::PgTypeInfo {
        <String as Type<Postgres>>::type_info()
    }

    fn compatible(ty: &sqlx::postgres::PgTypeInfo) -> bool {
        <String as Type<Postgres>>::compatible(ty)
    }
}

impl<'row> Decode<'row, Postgres> for LinkShare {
    fn decode(value: sqlx::postgres::PgValueRef<'row>) -> Result<Self, sqlx::error::BoxDynError> {
        let value = <String as Decode<Postgres>>::decode(value)?;
        DomainLinkShare::from_str(&value)
            .map(Self::from)
            .map_err(Into::into)
    }
}

impl From<LinkShare> for DomainLinkShare {
    fn from(value: LinkShare) -> Self {
        match value {
            LinkShare::Public => Self::Public,
            LinkShare::Team => Self::Team,
        }
    }
}

impl From<DomainLinkShare> for LinkShare {
    fn from(value: DomainLinkShare) -> Self {
        match value {
            DomainLinkShare::Public => Self::Public,
            DomainLinkShare::Team => Self::Team,
        }
    }
}
