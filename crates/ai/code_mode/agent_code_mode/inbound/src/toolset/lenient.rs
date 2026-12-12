//! Deserializers that accept the argument shapes MCP clients commonly send
//! for a list: the list itself, one value, or (for strings) one
//! comma-separated string; null reads as empty. The advertised schema stays a plain array.
//!
//! The value is read as JSON first and then as the expected shape, so a bad
//! item still fails with the item's own error (an unknown variant names the
//! variants) rather than an untagged enum's "did not match any variant".

use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// A list, or a single value as a list of one.
pub(super) fn one_or_many<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    match Value::deserialize(deserializer)? {
        Value::Null => Ok(Vec::new()),
        Value::Array(values) => values
            .into_iter()
            .map(|value| T::deserialize(value).map_err(D::Error::custom))
            .collect(),
        value => Ok(vec![T::deserialize(value).map_err(D::Error::custom)?]),
    }
}

/// A list of strings, or one string split at commas, each trimmed, empty
/// pieces dropped.
pub(super) fn strings<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    match Value::deserialize(deserializer)? {
        Value::Null => Ok(Vec::new()),
        Value::String(value) => Ok(value
            .split(',')
            .map(str::trim)
            .filter(|piece| !piece.is_empty())
            .map(String::from)
            .collect()),
        value => Vec::<String>::deserialize(value).map_err(D::Error::custom),
    }
}
