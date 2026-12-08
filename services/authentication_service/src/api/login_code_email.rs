//! The one address a login-code check is about.

#[cfg(test)]
mod test;

use std::borrow::Cow;

/// The `email` query value of `GET /oauth/passwordless/{code}`, after axum's
/// one URL decode. The rate limiter counts it and the handler looks the code
/// up by it, so the two can never see different addresses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::api) struct LoginCodeEmail(String);

/// Why an `email` query value names no address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(in crate::api) enum InvalidLoginCodeEmail {
    /// A `%` left after the decode: no address has one, and decoding it again
    /// would let one address arrive under many spellings.
    #[error("email still holds a percent escape")]
    PercentEscape,
    #[error("invalid email")]
    Invalid,
}

impl LoginCodeEmail {
    pub(in crate::api) fn parse(query_value: &str) -> Result<Self, InvalidLoginCodeEmail> {
        if query_value.contains('%') {
            return Err(InvalidLoginCodeEmail::PercentEscape);
        }
        let email = query_value.to_lowercase();
        if !email_validator::is_valid_email(&email) {
            return Err(InvalidLoginCodeEmail::Invalid);
        }
        Ok(Self(email))
    }

    /// The address the stored code is filed under.
    pub(in crate::api) fn address(&self) -> &str {
        &self.0
    }

    /// The key every alias of the address shares in the rate limits.
    pub(in crate::api) fn limit_key(&self) -> Cow<'_, str> {
        email_validator::remove_email_alias(&self.0).unwrap_or(Cow::Borrowed(self.0.as_str()))
    }
}
