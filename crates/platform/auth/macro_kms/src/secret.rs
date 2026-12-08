//! Plaintext holders: zeroized on drop, redacted in `Debug`, never displayed
//! or serialized.

use zeroize::{Zeroize, Zeroizing};

/// Secret bytes before sealing or after opening.
///
/// Use it immediately (as a request header, a form field) and drop it; never
/// log or cache it.
pub struct Plaintext(Zeroizing<Vec<u8>>);

impl Plaintext {
    /// Takes ownership of `bytes` without copying them.
    #[must_use]
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(Zeroizing::new(bytes))
    }

    /// The secret bytes. Never for a log, a span field, an error, or a
    /// response.
    #[must_use]
    pub fn expose(&self) -> &[u8] {
        &self.0
    }

    /// The bytes as a UTF-8 secret, moved rather than copied.
    pub fn into_secret_string(mut self) -> Result<SecretString, NotUtf8> {
        let bytes = std::mem::take(&mut *self.0);
        match String::from_utf8(bytes) {
            Ok(text) => Ok(SecretString(Zeroizing::new(text))),
            Err(error) => {
                error.into_bytes().zeroize();
                Err(NotUtf8)
            }
        }
    }
}

impl From<SecretString> for Plaintext {
    fn from(mut secret: SecretString) -> Self {
        Self::new(std::mem::take(&mut *secret.0).into_bytes())
    }
}

impl std::fmt::Debug for Plaintext {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Plaintext(redacted)")
    }
}

/// A secret string: a token, an API key.
pub struct SecretString(Zeroizing<String>);

impl SecretString {
    /// Takes ownership of `secret` without copying it.
    #[must_use]
    pub fn new(secret: String) -> Self {
        Self(Zeroizing::new(secret))
    }

    /// The secret. Never for a log, a span field, an error, or a response.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for SecretString {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SecretString(redacted)")
    }
}

/// Decrypted bytes were not UTF-8. Carries nothing about them.
#[derive(Debug, thiserror::Error)]
#[error("plaintext is not utf-8")]
pub struct NotUtf8;
