//! Typed payment-card values.
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use super::Error;

// Deliberately not `Debug`: it is stored with the card's other values in the provider.
/// Card expiry: the last month the card can be used.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PasswordCardExpiry)]
pub struct CardExpiry {
    /// Four-digit year.
    #[schema(value_type = u16, minimum = 2000, maximum = 2099)]
    pub year: ExpiryYear,
    /// Month of the year, 1 for January.
    #[schema(value_type = u8, minimum = 1, maximum = 12)]
    pub month: ExpiryMonth,
}

/// A month of the year, 1 to 12.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
#[serde(try_from = "u8", into = "u8")]
pub struct ExpiryMonth(u8);

impl TryFrom<u8> for ExpiryMonth {
    type Error = Error;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        if !(1..=12).contains(&value) {
            return Err(Error::Invalid);
        }
        Ok(Self(value))
    }
}

impl From<ExpiryMonth> for u8 {
    fn from(value: ExpiryMonth) -> Self {
        value.0
    }
}

/// First year a card expiry may name.
const FIRST_EXPIRY_YEAR: u16 = 2000;
/// Last year a card expiry may name.
const LAST_EXPIRY_YEAR: u16 = 2099;

/// A four-digit card expiry year, 2000 to 2099.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
#[serde(try_from = "u16", into = "u16")]
pub struct ExpiryYear(u16);

impl TryFrom<u16> for ExpiryYear {
    type Error = Error;
    fn try_from(value: u16) -> Result<Self, Self::Error> {
        if !(FIRST_EXPIRY_YEAR..=LAST_EXPIRY_YEAR).contains(&value) {
            return Err(Error::Invalid);
        }
        Ok(Self(value))
    }
}

impl From<ExpiryYear> for u16 {
    fn from(value: ExpiryYear) -> Self {
        value.0
    }
}

#[cfg(test)]
mod test;
