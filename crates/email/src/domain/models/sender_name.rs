//! The name an inbox's owner chose for the `From` header of its outgoing mail.

use serde::{Deserialize, Deserializer, Serialize};

#[cfg(test)]
mod test;

/// Longest accepted name, in characters.
pub const MAX_SENDER_NAME_CHARS: usize = 100;

/// A trimmed, non-empty sender name with no control or line-breaking
/// characters, so it can never break out of a header line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(feature = "axum", feature = "schema"), derive(utoipa::ToSchema))]
#[cfg_attr(any(feature = "axum", feature = "schema"), schema(value_type = String))]
#[serde(transparent)]
pub struct SenderDisplayName(String);

/// Why a submitted sender name was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidSenderName {
    #[error("sender name is longer than {MAX_SENDER_NAME_CHARS} characters")]
    TooLong,
    #[error("sender name contains a control or line-breaking character")]
    ControlCharacter,
}

impl SenderDisplayName {
    /// Trim surrounding whitespace. A blank name is no name.
    pub fn parse(raw: &str) -> Result<Option<Self>, InvalidSenderName> {
        let name = raw.trim();
        if name.is_empty() {
            return Ok(None);
        }
        // U+2028/U+2029 are not `Cc` but still end a line in some renderers.
        if name
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        {
            return Err(InvalidSenderName::ControlCharacter);
        }
        if name.chars().count() > MAX_SENDER_NAME_CHARS {
            return Err(InvalidSenderName::TooLong);
        }
        Ok(Some(Self(name.to_owned())))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

/// Request field: a blank name is none, anything else must be valid.
pub fn deserialize_optional<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<SenderDisplayName>, D::Error> {
    match Option::<String>::deserialize(deserializer)? {
        Some(raw) => SenderDisplayName::parse(&raw).map_err(serde::de::Error::custom),
        None => Ok(None),
    }
}

/// A partial update's instruction for the saved name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum SenderNameChange {
    /// The field was absent: leave the saved name as it is.
    #[default]
    Keep,
    /// `null` or a blank string: send from the bare address.
    Clear,
    Set(SenderDisplayName),
}

impl<'de> Deserialize<'de> for SenderNameChange {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match deserialize_optional(deserializer)? {
            Some(name) => Self::Set(name),
            None => Self::Clear,
        })
    }
}
