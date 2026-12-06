//! The KMS port.

use std::sync::Arc;

use crate::context::EncryptionContext;
use crate::data_key::DataKey;
use crate::error::KmsError;
use crate::secret::Plaintext;
use crate::types::{KmsCiphertext, KmsKeyArn, KmsKeyId};

/// A freshly generated data key.
#[derive(Debug)]
pub struct GeneratedDataKey {
    /// The key in plaintext, for sealing in memory.
    pub plaintext: DataKey,
    /// The key wrapped by KMS, to store.
    pub ciphertext: KmsCiphertext,
    /// The KMS key that wrapped it.
    pub kms_key_id: KmsKeyArn,
}

/// The KMS operations the ciphers need.
///
/// `#[async_trait]` because composition roots hold it as `Arc<dyn Kms>`
/// (CS-60).
#[async_trait::async_trait]
pub trait Kms: Send + Sync {
    /// `kms:Encrypt` under `key` and `context`: the ciphertext, and the key
    /// that produced it.
    async fn encrypt(
        &self,
        key: &KmsKeyId,
        context: &EncryptionContext,
        plaintext: &Plaintext,
    ) -> Result<(KmsCiphertext, KmsKeyArn), KmsError>;

    /// `kms:Decrypt`, naming `key` so a blob under any other key is refused.
    /// KMS refuses unless `context` matches the one used to encrypt.
    async fn decrypt(
        &self,
        key: &KmsKeyId,
        ciphertext: &KmsCiphertext,
        context: &EncryptionContext,
    ) -> Result<Plaintext, KmsError>;

    /// `kms:GenerateDataKey` for a 256-bit AES key under `key` and `context`.
    async fn generate_data_key(
        &self,
        key: &KmsKeyId,
        context: &EncryptionContext,
    ) -> Result<GeneratedDataKey, KmsError>;
}

#[async_trait::async_trait]
impl<Inner> Kms for Arc<Inner>
where
    Inner: Kms + ?Sized,
{
    async fn encrypt(
        &self,
        key: &KmsKeyId,
        context: &EncryptionContext,
        plaintext: &Plaintext,
    ) -> Result<(KmsCiphertext, KmsKeyArn), KmsError> {
        (**self).encrypt(key, context, plaintext).await
    }

    async fn decrypt(
        &self,
        key: &KmsKeyId,
        ciphertext: &KmsCiphertext,
        context: &EncryptionContext,
    ) -> Result<Plaintext, KmsError> {
        (**self).decrypt(key, ciphertext, context).await
    }

    async fn generate_data_key(
        &self,
        key: &KmsKeyId,
        context: &EncryptionContext,
    ) -> Result<GeneratedDataKey, KmsError> {
        (**self).generate_data_key(key, context).await
    }
}

/// Which key a cipher names on decrypt (decision D2).
#[derive(Clone, Debug)]
pub(crate) enum DecryptKey {
    /// The key the row recorded.
    Recorded,
    /// The configured key, whatever the row recorded: a blob wrapped under
    /// any other key is refused even if this role could use that key.
    Configured(KmsKeyId),
}

impl DecryptKey {
    pub(crate) fn resolve(&self, recorded: &KmsKeyArn) -> KmsKeyId {
        match self {
            Self::Recorded => KmsKeyId::from(recorded.clone()),
            Self::Configured(key) => key.clone(),
        }
    }
}
