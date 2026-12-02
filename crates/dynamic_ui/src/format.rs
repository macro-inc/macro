//! How a widget's numbers read: one format shared by charts, tables and
//! stats.

use nutype::nutype;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use specta::Type;

/// How numbers read: plain, money or a percentage, with a unit and a fixed
/// number of decimals. Give money style "currency", in the workspace's
/// currency (USD when the data names none), and shares style "percent".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
pub struct NumberFormat {
    /// "currency" reads in `currency`; "percent" reads a fraction as a
    /// percentage, so 0.25 is 25%.
    pub style: NumberStyle,
    /// An ISO 4217 code such as "USD" or "EUR", for style "currency" only;
    /// USD when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub currency: Option<String>,
    /// A short unit after the number, such as "hrs" or "pts", for style
    /// "number" only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub unit: Option<String>,
    /// Digits after the decimal point, 0 to 4; as many as the value needs
    /// when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<u8>", range(max = 4))]
    #[specta(optional, type = u8)]
    pub decimals: Option<Decimals>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum NumberStyle {
    Number,
    Currency,
    Percent,
}

/// Digits after the decimal point.
#[nutype(
    validate(less_or_equal = 4),
    derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)
)]
pub struct Decimals(u8);

/// What a format cannot say. Each reads after the widget's place.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub(crate) enum FormatProblem {
    #[error("should give a currency only with style \"currency\"")]
    Currency,
    #[error("should give the currency as a three-letter ISO 4217 code such as \"USD\"")]
    CurrencyCode,
    #[error("should give a unit only with style \"number\"")]
    Unit,
}

/// Why a format's parts do not go together, if they do not.
pub(crate) fn format_problem(format: &NumberFormat) -> Option<FormatProblem> {
    if let Some(code) = &format.currency {
        if format.style != NumberStyle::Currency {
            return Some(FormatProblem::Currency);
        }
        if code.len() != 3 || !code.bytes().all(|byte| byte.is_ascii_uppercase()) {
            return Some(FormatProblem::CurrencyCode);
        }
    }
    if format.unit.is_some() && format.style != NumberStyle::Number {
        return Some(FormatProblem::Unit);
    }
    None
}
