//! Helpers for a service's proto ↔ domain conversions. Domain → proto is
//! infallible (`From`); proto → domain validates (`TryFrom`) and fails with
//! a [`ConversionError`] naming the proto field, which a server answers as
//! its invalid-argument code and a client reports as
//! [`RpcError::InvalidAnswer`](crate::error::RpcError::InvalidAnswer).
//!
//! The macros [`required!`](crate::required), [`required_into!`](crate::required_into),
//! [`narrow!`](crate::narrow) and [`date_time!`](crate::date_time) take
//! `message.field` and label a failure with the field's name, so the label
//! is never written twice.

use chrono::{DateTime, Utc};

#[cfg(test)]
mod test;

/// A proto message that does not make a valid domain value.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConversionError {
    /// A required field (a message, a `oneof`, or an enum left
    /// unspecified) is absent.
    #[error("{field} is missing")]
    Missing {
        /// The field, as the proto names it.
        field: &'static str,
    },
    /// A field's value is out of range or malformed.
    #[error("{field} is invalid: {reason}")]
    Invalid {
        /// The field, as the proto names it.
        field: &'static str,
        /// Why.
        reason: String,
    },
}

/// `field` holds an invalid value, for `reason`.
pub fn invalid(field: &'static str, reason: impl std::fmt::Display) -> ConversionError {
    ConversionError::Invalid {
        field,
        reason: reason.to_string(),
    }
}

/// The value of a field proto3 makes optional but the contract requires (a
/// message or a `oneof`).
pub fn required<Value>(
    value: Option<Value>,
    field: &'static str,
) -> Result<Value, ConversionError> {
    value.ok_or(ConversionError::Missing { field })
}

/// A required field converted to its domain type with its `TryFrom`.
pub fn required_into<Proto, Domain>(
    value: Option<Proto>,
    field: &'static str,
) -> Result<Domain, ConversionError>
where
    Domain: TryFrom<Proto, Error = ConversionError>,
{
    required(value, field)?.try_into()
}

/// `required(message.field, "field")`: a required field of a message, its
/// diagnostic label the field's name.
#[macro_export]
macro_rules! required {
    ($message:ident . $field:ident) => {
        $crate::convert::required($message.$field, stringify!($field))
    };
}

/// `required_into(message.field, "field")`: a required field converted to
/// its domain type, its diagnostic label the field's name.
#[macro_export]
macro_rules! required_into {
    ($message:ident . $field:ident) => {
        $crate::convert::required_into($message.$field, stringify!($field))
    };
}

/// `narrow(message.field, "field")`: an integer field in the domain's
/// width, its diagnostic label the field's name.
#[macro_export]
macro_rules! narrow {
    ($message:ident . $field:ident) => {
        $crate::convert::narrow($message.$field, stringify!($field))
    };
}

/// `date_time(message.field, "field")`: a required timestamp field, its
/// diagnostic label the field's name.
#[macro_export]
macro_rules! date_time {
    ($message:ident . $field:ident) => {
        $crate::convert::date_time($message.$field, stringify!($field))
    };
}

/// A proto enum value, read as the domain enum `map` makes of it. `map`
/// answers `None` for the enum's `UNSPECIFIED` value, which is a missing
/// field; a number this build does not know is invalid.
pub fn enumeration<Proto, Domain>(
    value: i32,
    field: &'static str,
    map: impl FnOnce(Proto) -> Option<Domain>,
) -> Result<Domain, ConversionError>
where
    Proto: TryFrom<i32>,
{
    let known =
        Proto::try_from(value).map_err(|_| invalid(field, format!("unknown value {value}")))?;
    map(known).ok_or(ConversionError::Missing { field })
}

/// A `uint32` field narrowed to the domain's smaller integer.
pub fn narrow<Narrow: TryFrom<u32>>(
    value: u32,
    field: &'static str,
) -> Result<Narrow, ConversionError> {
    Narrow::try_from(value).map_err(|_| invalid(field, format!("{value} is out of range")))
}

/// A time as `google.protobuf.Timestamp`.
pub fn timestamp(value: DateTime<Utc>) -> prost_types::Timestamp {
    prost_types::Timestamp {
        seconds: value.timestamp(),
        // Below 10^9, so it fits.
        nanos: i32::try_from(value.timestamp_subsec_nanos()).unwrap_or(i32::MAX),
    }
}

/// The largest `google.protobuf.Timestamp.nanos`.
const MAX_NANOS: u32 = 999_999_999;

/// A required `google.protobuf.Timestamp` as a time.
pub fn date_time(
    value: Option<prost_types::Timestamp>,
    field: &'static str,
) -> Result<DateTime<Utc>, ConversionError> {
    let value = required(value, field)?;
    let nanos = u32::try_from(value.nanos).map_err(|_| invalid(field, "negative nanos"))?;
    // chrono reads 10^9 and up as a leap second; protobuf allows none.
    if nanos > MAX_NANOS {
        return Err(invalid(field, format!("nanos {nanos} above {MAX_NANOS}")));
    }
    DateTime::from_timestamp(value.seconds, nanos).ok_or_else(|| invalid(field, "out of range"))
}

/// An optional `google.protobuf.Timestamp` as a time.
pub fn optional_date_time(
    value: Option<prost_types::Timestamp>,
    field: &'static str,
) -> Result<Option<DateTime<Utc>>, ConversionError> {
    value.map(|value| date_time(Some(value), field)).transpose()
}
