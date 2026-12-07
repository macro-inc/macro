//! A long-lived data key per owner, wrapped by KMS.

#[cfg(test)]
mod test;

use crate::context::EncryptionContext;
use crate::data_key::DataKey;
use crate::error::CipherError;
use crate::kms::{DecryptKey, Kms};
use crate::types::{KmsCiphertext, KmsKeyArn, KmsKeyId, SchemeVersion};

/// A data key wrapped by KMS, ready for its columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrappedDataKey {
    /// The data key, wrapped by KMS.
    pub ciphertext: KmsCiphertext,
    /// The KMS key that wrapped it.
    pub kms_key_id: KmsKeyArn,
    /// The scheme that produced it.
    pub version: SchemeVersion,
}

/// Generates and unwraps one data key per owner, for stores that seal too
/// many values for a KMS call each. KMS is called once to generate the key and
/// once each time a process unwraps it; [`DataKey::seal`] does the rest.
#[derive(Clone)]
pub struct DataKeyWrapper<K> {
    kms: K,
    key: KmsKeyId,
    decrypt_key: DecryptKey,
}

impl<K> DataKeyWrapper<K> {
    /// Generates under `key`; unwraps with the key each row recorded.
    pub fn writer(kms: K, key: KmsKeyId) -> Self {
        Self {
            kms,
            key,
            decrypt_key: DecryptKey::Recorded,
        }
    }

    /// Generates under `key` and unwraps only with `key`, ignoring the key a
    /// row recorded, as the WhatsApp store does.
    pub fn pinned(kms: K, key: KmsKeyId) -> Self {
        Self {
            kms,
            key: key.clone(),
            decrypt_key: DecryptKey::Configured(key),
        }
    }
}

impl<K: Kms> DataKeyWrapper<K> {
    /// A fresh data key bound to `context`, and its wrapped form to store.
    pub async fn generate(
        &self,
        context: &EncryptionContext,
    ) -> Result<(DataKey, WrappedDataKey), CipherError> {
        let generated = self.kms.generate_data_key(&self.key, context).await?;
        let wrapped = WrappedDataKey {
            ciphertext: generated.ciphertext,
            kms_key_id: generated.kms_key_id,
            version: context.version(),
        };
        Ok((generated.plaintext, wrapped))
    }

    /// Unwraps `wrapped`, which KMS refuses unless `context` matches.
    pub async fn unwrap(
        &self,
        context: &EncryptionContext,
        wrapped: &WrappedDataKey,
    ) -> Result<DataKey, CipherError> {
        if wrapped.version != context.version() {
            return Err(CipherError::UnsupportedVersion(wrapped.version.get()));
        }

        let key = self.decrypt_key.resolve(&wrapped.kms_key_id);
        let plaintext = self.kms.decrypt(&key, &wrapped.ciphertext, context).await?;
        DataKey::from_bytes(plaintext.expose())
    }
}
