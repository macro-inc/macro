//! Typed payment-card values.
use nom::Parser;
use nom::branch::alt;
use nom::character::complete::{char, digit1, one_of, space0, space1};
use nom::combinator::{all_consuming, map_res, verify};
use nom::sequence::delimited;
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use super::{Error, SecretString, SecretValues};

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

impl CardExpiry {
    /// Label of the custom field a card kept its expiry in, as free text,
    /// before `cardExpiry` existed. Both the web form and the importers wrote it.
    pub const LEGACY_FIELD_LABEL: &str = "Expires";

    /// Read a card saved before `cardExpiry`: move the first `Expires` field
    /// that reads as a month and year into `card_expiry`. A value that doesn't
    /// read stays an ordinary custom field, for the person to see and fix. The
    /// card's next save stores the typed form. Does nothing once `card_expiry`
    /// is set.
    pub fn adopt_legacy(values: &mut SecretValues) {
        if values.card_expiry.is_some() {
            return;
        }

        let legacy = values
            .fields
            .iter()
            .enumerate()
            .find_map(|(position, field)| {
                let labelled = field
                    .label
                    .trim()
                    .eq_ignore_ascii_case(Self::LEGACY_FIELD_LABEL);
                labelled
                    .then(|| Self::parse_legacy(&field.value.0))
                    .flatten()
                    .map(|expiry| (position, expiry))
            });

        if let Some((position, expiry)) = legacy {
            values.fields.remove(position);
            values.card_expiry = Some(expiry);
        }
    }

    /// A free-text expiry as people and exporters write it: `MM/YY`,
    /// `MM/YYYY` (also with `-`, `.` or spaces between, and a one-digit
    /// month), or `YYYY-MM`. A two-digit year is in the 2000s.
    pub fn parse_legacy(text: &str) -> Option<Self> {
        let separator = alt((
            delimited(space0, one_of("/-."), space0).map(|_| ()),
            space1.map(|_| ()),
        ));
        let month_first = (
            digits(1..=2),
            separator,
            alt((digits(4..=4), digits(2..=2).map(|year| year + 2000))),
        )
            .map(|(month, (), year)| (year, month));
        let year_first =
            (digits(4..=4), char('-'), digits(1..=2)).map(|(year, _, month)| (year, month));

        let (_, (year, month)) = all_consuming(alt((year_first, month_first)))
            .parse(text.trim())
            .ok()?;
        Some(Self {
            year: ExpiryYear::try_from(year).ok()?,
            month: ExpiryMonth::try_from(u8::try_from(month).ok()?).ok()?,
        })
    }
}

/// A run of ASCII digits whose length is in `lengths`, as a number.
fn digits<'a>(
    lengths: std::ops::RangeInclusive<usize>,
) -> impl Parser<&'a str, Output = u16, Error = nom::error::Error<&'a str>> {
    map_res(
        verify(digit1, move |run: &str| lengths.contains(&run.len())),
        str::parse::<u16>,
    )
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

/// A payment card's network, derived from its number when the number is
/// written or revealed. Not secret: at most the number's first digit or two.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    strum::EnumString,
    strum::IntoStaticStr,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
#[schema(as = PasswordCardBrand)]
pub enum CardBrand {
    /// Visa, Visa Electron included.
    Visa,
    /// Mastercard.
    Mastercard,
    /// American Express.
    AmericanExpress,
    /// Discover.
    Discover,
    /// Diners Club.
    DinersClub,
    /// JCB.
    Jcb,
    /// UnionPay.
    UnionPay,
    /// Maestro.
    Maestro,
    /// Mir.
    Mir,
    /// A network recognized by the number but without a mark of its own here.
    Other,
}

impl CardBrand {
    /// The network a card number belongs to, by its leading digits. `None` when
    /// the number has anything but digits, spaces and dashes, or no known
    /// network starts that way.
    pub fn detect(number: &SecretString) -> Option<Self> {
        let number = number.0.as_str();
        if !number
            .chars()
            .all(|character| character.is_ascii_digit() || character == ' ' || character == '-')
        {
            return None;
        }

        // Sized up front so the copy never reallocates and leaves an
        // unzeroed buffer behind.
        let mut digits = String::with_capacity(number.len());
        digits.extend(number.chars().filter(char::is_ascii_digit));
        let card_type = card_validate::Validate::evaluate_type(&digits);
        digits.zeroize();

        Some(match card_type.ok()? {
            card_validate::Type::Visa | card_validate::Type::VisaElectron => Self::Visa,
            card_validate::Type::MasterCard => Self::Mastercard,
            card_validate::Type::Amex => Self::AmericanExpress,
            card_validate::Type::Discover => Self::Discover,
            card_validate::Type::DinersClub => Self::DinersClub,
            card_validate::Type::JCB => Self::Jcb,
            card_validate::Type::UnionPay => Self::UnionPay,
            card_validate::Type::Maestro => Self::Maestro,
            card_validate::Type::MIR => Self::Mir,
            // Networks without a mark here, and any the library adds later
            // (its `Type` is non-exhaustive).
            _ => Self::Other,
        })
    }
}

/// A card's brand and the value version whose number it was read from. Readers
/// show it only while that version is current, so a save by a binary that
/// doesn't keep it never leaves a stale brand on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DerivedCardBrand {
    /// Network the number belongs to.
    pub brand: CardBrand,
    /// Committed provider value version holding that number.
    pub version: i32,
}

#[cfg(test)]
mod test;
