//! The key computer pricing looks a price up by. Every computer is the one
//! [`crate::domain::spec::COMPUTER_SPEC`] and every purchase prices as
//! [`ComputerSize::Standard`]; this leaves with computer charging and is in
//! no computer API.

use serde::{Deserialize, Serialize};

/// A size a team can buy.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    strum::AsRefStr,
    strum::EnumString,
    strum::EnumIter,
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "outbound", derive(sqlx::Type))]
#[cfg_attr(
    feature = "outbound",
    sqlx(type_name = "computer_size", rename_all = "snake_case")
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ComputerSize {
    /// Standard resource tier.
    Standard,
    /// Large resource tier.
    Large,
    /// Extra-large resource tier.
    Xl,
}

impl ComputerSize {
    /// The name people see, as Settings shows it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Large => "Large",
            Self::Xl => "XL",
        }
    }
}

impl ComputerSize {
    /// All supported computer sizes in catalog order.
    pub const ALL: [ComputerSize; 3] = [Self::Standard, Self::Large, Self::Xl];
}

