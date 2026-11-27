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

// Teams is the only adapter with an enum-valued LinkShare bind.
impl LinkShare {
    fn as_str(self) -> &'static str {
        match self {
            Self::Public => "PUBLIC",
            Self::Team => "TEAM",
        }
    }
}

impl<'query> sqlx::Encode<'query, Postgres> for LinkShare {
    fn encode_by_ref(
        &self,
        buffer: &mut sqlx::postgres::PgArgumentBuffer,
    ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        let value = self.as_str();
        <&str as sqlx::Encode<Postgres>>::encode_by_ref(&value, buffer)
    }

    fn size_hint(&self) -> usize {
        self.as_str().len()
    }
}

#[cfg(test)]
mod test;

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "\"team_plan\"", rename_all = "snake_case")]
pub(super) enum TeamPlan {
    Idea,
    PreSeed,
    Seed,
    SeriesA,
    Growth,
}

impl From<crate::sdk_domain::model::TeamPlan> for TeamPlan {
    fn from(value: crate::sdk_domain::model::TeamPlan) -> Self {
        match value {
            crate::sdk_domain::model::TeamPlan::Idea => Self::Idea,
            crate::sdk_domain::model::TeamPlan::PreSeed => Self::PreSeed,
            crate::sdk_domain::model::TeamPlan::Seed => Self::Seed,
            crate::sdk_domain::model::TeamPlan::SeriesA => Self::SeriesA,
            crate::sdk_domain::model::TeamPlan::Growth => Self::Growth,
        }
    }
}

impl From<TeamPlan> for crate::sdk_domain::model::TeamPlan {
    fn from(value: TeamPlan) -> Self {
        match value {
            TeamPlan::Idea => Self::Idea,
            TeamPlan::PreSeed => Self::PreSeed,
            TeamPlan::Seed => Self::Seed,
            TeamPlan::SeriesA => Self::SeriesA,
            TeamPlan::Growth => Self::Growth,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "\"team_role\"", rename_all = "lowercase")]
pub(super) enum TeamRole {
    Member,
    Admin,
    Owner,
}

impl From<crate::sdk_domain::model::TeamRole> for TeamRole {
    fn from(value: crate::sdk_domain::model::TeamRole) -> Self {
        match value {
            crate::sdk_domain::model::TeamRole::Member => Self::Member,
            crate::sdk_domain::model::TeamRole::Admin => Self::Admin,
            crate::sdk_domain::model::TeamRole::Owner => Self::Owner,
        }
    }
}

impl From<TeamRole> for crate::sdk_domain::model::TeamRole {
    fn from(value: TeamRole) -> Self {
        match value {
            TeamRole::Member => Self::Member,
            TeamRole::Admin => Self::Admin,
            TeamRole::Owner => Self::Owner,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "\"seat_plan\"", rename_all = "snake_case")]
pub(super) enum SeatPlan {
    Premium,
    Business,
    Max,
}

impl From<crate::sdk_domain::model::SeatPlan> for SeatPlan {
    fn from(value: crate::sdk_domain::model::SeatPlan) -> Self {
        match value {
            crate::sdk_domain::model::SeatPlan::Premium => Self::Premium,
            crate::sdk_domain::model::SeatPlan::Business => Self::Business,
            crate::sdk_domain::model::SeatPlan::Max => Self::Max,
        }
    }
}

impl From<SeatPlan> for crate::sdk_domain::model::SeatPlan {
    fn from(value: SeatPlan) -> Self {
        match value {
            SeatPlan::Premium => Self::Premium,
            SeatPlan::Business => Self::Business,
            SeatPlan::Max => Self::Max,
        }
    }
}
