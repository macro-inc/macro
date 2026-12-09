//! Secret-bearing types and the envelope-encryption port.

use macro_kms::{CipherError, SealedEnvelope, SecretString};

/// A Microsoft refresh token that clears its allocation when dropped.
pub struct MicrosoftRefreshToken(SecretString);

impl MicrosoftRefreshToken {
    pub fn new(value: String) -> Self {
        Self(SecretString::new(value))
    }

    pub fn as_str(&self) -> &str {
        self.0.expose()
    }

    pub fn into_secret(self) -> SecretString {
        self.0
    }
}

impl From<SecretString> for MicrosoftRefreshToken {
    fn from(secret: SecretString) -> Self {
        Self(secret)
    }
}

/// Encrypts and decrypts Microsoft refresh-token envelopes, bound to the
/// FusionAuth user that owns the grant and its mailbox.
#[cfg_attr(test, mockall::automock)]
#[async_trait::async_trait]
pub trait MicrosoftTokenCipher: Send + Sync {
    async fn encrypt(
        &self,
        fusionauth_user_id: &str,
        email_address: &str,
        refresh_token: MicrosoftRefreshToken,
    ) -> Result<SealedEnvelope, MicrosoftTokenCipherError>;

    async fn decrypt(
        &self,
        fusionauth_user_id: &str,
        email_address: &str,
        envelope: &SealedEnvelope,
    ) -> Result<MicrosoftRefreshToken, MicrosoftTokenCipherError>;
}

#[derive(Debug, thiserror::Error)]
pub enum MicrosoftTokenCipherError {
    #[error("Microsoft token identity is malformed")]
    MalformedIdentity,
    #[error("Microsoft token plaintext is malformed")]
    MalformedPlaintext,
    #[error(transparent)]
    Cipher(#[from] CipherError),
}
