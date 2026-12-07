//! Connection state sealed in a `macro_kms` envelope: a fresh owner-bound KMS
//! data key per write, AES-256-GCM locally.

#[cfg(test)]
mod test;

use std::collections::HashMap;

use async_trait::async_trait;
use macro_kms::{
    EncryptionContext, EnvelopeCipher, Kms, KmsKeyId, Plaintext, Purpose, SchemeVersion,
    SealedEnvelope,
};

use codex_connection_core::{ConnectionError, ConnectionState, StateCipher};

const CODEX_OAUTH_CONNECTION: Purpose = Purpose::new("codex-oauth-connection");
const VERSION: SchemeVersion = SchemeVersion::new(1);

/// Seals the whole serialized [`ConnectionState`]; data keys are never cached
/// between operations.
pub struct KmsStateCipher<K> {
    cipher: EnvelopeCipher<K>,
}

impl<K> KmsStateCipher<K> {
    /// Generates data keys under `key` and unwraps with the key each row
    /// recorded. Requires `kms:GenerateDataKey` and `kms:Decrypt`.
    pub fn writer(kms: K, key: KmsKeyId) -> Self {
        Self {
            cipher: EnvelopeCipher::writer(kms, key),
        }
    }
}

/// The exact KMS context and associated data Codex rows were written with
/// before `macro_kms`: an unprefixed map, and a JSON array as associated data.
///
/// Stays until a migration re-encrypts `codex_connections` under
/// [`EncryptionContext::new`].
fn context(owner: &str) -> Result<EncryptionContext, ConnectionError> {
    let kms_context = HashMap::from([
        (
            "purpose".to_owned(),
            CODEX_OAUTH_CONNECTION.as_str().to_owned(),
        ),
        ("owner".to_owned(), owner.to_owned()),
        ("version".to_owned(), VERSION.get().to_string()),
    ]);
    let associated_data =
        serde_json::to_vec(&(CODEX_OAUTH_CONNECTION.as_str(), VERSION.get(), owner))
            .map_err(|_| ConnectionError::Encryption)?;
    EncryptionContext::unmigrated(
        CODEX_OAUTH_CONNECTION,
        VERSION,
        kms_context,
        Some(associated_data),
    )
    .map_err(|_| ConnectionError::Encryption)
}

#[async_trait]
impl<K: Kms + 'static> StateCipher for KmsStateCipher<K> {
    async fn encrypt(
        &self,
        owner: &str,
        state: &ConnectionState,
    ) -> Result<SealedEnvelope, ConnectionError> {
        let plaintext =
            Plaintext::new(serde_json::to_vec(state).map_err(|_| ConnectionError::Encryption)?);
        self.cipher
            .seal(&context(owner)?, &plaintext)
            .await
            .map_err(|_| ConnectionError::Encryption)
    }

    async fn decrypt(
        &self,
        owner: &str,
        envelope: &SealedEnvelope,
    ) -> Result<ConnectionState, ConnectionError> {
        let plaintext = self
            .cipher
            .open(&context(owner)?, envelope)
            .await
            .map_err(|_| ConnectionError::Encryption)?;
        serde_json::from_slice(plaintext.expose()).map_err(|_| ConnectionError::Encryption)
    }
}
