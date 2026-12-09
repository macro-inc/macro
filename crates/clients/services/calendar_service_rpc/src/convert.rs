//! The one place proto messages and the API's types meet.
//!
//! API type → proto is infallible (`From`); proto → API type validates
//! (`TryFrom`, or a function for a request whose parts are several arguments)
//! and fails with a [`ConversionError`] naming the field.

mod mutations;
mod scheduling;

#[cfg(test)]
mod test;

use chrono::NaiveDate;
use chrono_tz::Tz;
use macro_rpc::convert::{ConversionError, invalid};
use uuid::Uuid;

use crate::api::MacroUserIdStr;

pub(crate) use mutations::*;
pub(crate) use scheduling::*;

pub(crate) fn uuid(value: &str, field: &'static str) -> Result<Uuid, ConversionError> {
    Uuid::parse_str(value).map_err(|error| invalid(field, error))
}

pub(crate) fn optional_uuid(
    value: Option<String>,
    field: &'static str,
) -> Result<Option<Uuid>, ConversionError> {
    value.as_deref().map(|v| uuid(v, field)).transpose()
}

/// A Macro user id. The id carries an email address, so name the failure,
/// never the value.
pub(crate) fn macro_user_id(
    value: String,
    field: &'static str,
) -> Result<MacroUserIdStr<'static>, ConversionError> {
    if value.is_empty() {
        return Err(ConversionError::Missing { field });
    }
    MacroUserIdStr::try_from(value).map_err(|_| invalid(field, "not a macro user id"))
}

pub(crate) fn non_empty(value: String, field: &'static str) -> Result<String, ConversionError> {
    if value.is_empty() {
        return Err(ConversionError::Missing { field });
    }
    Ok(value)
}

pub(crate) fn format_naive_date(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

pub(crate) fn naive_date(value: &str, field: &'static str) -> Result<NaiveDate, ConversionError> {
    if value.is_empty() {
        return Err(ConversionError::Missing { field });
    }
    let parsed = NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|_| invalid(field, "expected YYYY-MM-DD"))?;
    if format_naive_date(parsed) != value {
        return Err(invalid(field, "expected YYYY-MM-DD"));
    }
    Ok(parsed)
}

pub(crate) fn time_zone(value: &str, field: &'static str) -> Result<Tz, ConversionError> {
    if value.is_empty() {
        return Err(ConversionError::Missing { field });
    }
    value
        .parse::<Tz>()
        .map_err(|_| invalid(field, "not a known IANA time zone"))
}

pub(crate) fn finite_f64(value: f64, field: &'static str) -> Result<f64, ConversionError> {
    if !value.is_finite() {
        return Err(invalid(field, "must be finite"));
    }
    Ok(value)
}
