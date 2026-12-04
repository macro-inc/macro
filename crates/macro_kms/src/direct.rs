//! Direct `kms:Encrypt` / `kms:Decrypt`.

#[cfg(test)]
mod test;

use crate::context::EncryptionContext;
use crate::error::CipherError;
use crate::kms::{DecryptKey, Kms};
use crate::secret::Plaintext;
use crate::types::{KmsCiphertext, KmsKeyArn, KmsKeyId, SchemeVersion};

/// KMS refuses direct encryption of more than this many bytes.
pub const DIRECT_MAX_PLAINTEXT_BYTES: usize = 4096;

/// A secret encrypted directly by KMS, ready for its columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealedDirect {
    /// The KMS ciphertext blob.
    pub ciphertext: KmsCiphertext,
    /// The key that encrypted it.
    pub kms_key_id: KmsKeyArn,
    /// The scheme that produced it.
    pub version: SchemeVersion,
}

/// Seals secrets of at most 4 KiB with one KMS call each.
///
/// The key never leaves KMS, so every read is a KMS call that CloudTrail
/// records and the encryption context gates.
#[derive(Clone)]
pub struct DirectCipher<K> {
    kms: K,
    writer_key: Option<KmsKeyId>,
    decrypt_key: DecryptKey,
}

impl<K> DirectCipher<K> {
    /// Encrypts under `key`; decrypts with the key each row recorded.
    pub fn writer(kms: K, key: KmsKeyId) -> Self {
        Self {
            kms,
            writer_key: Some(key),
            decrypt_key: DecryptKey::Recorded,
        }
    }

    /// Decrypts only, with the key each row recorded. For a service that
    /// reads secrets another service writes, so its role need not grant
    /// `kms:Encrypt` and it has no key id to configure.
    pub fn reader(kms: K) -> Self {
        Self {
            kms,
            writer_key: None,
            decrypt_key: DecryptKey::Recorded,
        }
    }

    /// Encrypts under `key` and decrypts only with `key`, ignoring the key a
    /// row recorded.
    pub fn pinned(kms: K, key: KmsKeyId) -> Self {
        Self {
            kms,
            writer_key: Some(key.clone()),
            decrypt_key: DecryptKey::Configured(key),
        }
    }
}

impl<K: Kms> DirectCipher<K> {
    /// Encrypts `plaintext`, bound to `context`.
    pub async fn seal(
        &self,
        context: &EncryptionContext,
        plaintext: &Plaintext,
    ) -> Result<SealedDirect, CipherError> {
        // A reader asked to seal is a wiring mistake, not a runtime
        // condition: fail rather than pick a key.
        let key = self.writer_key.as_ref().ok_or(CipherError::ReadOnly)?;
        if plaintext.expose().len() > DIRECT_MAX_PLAINTEXT_BYTES {
            return Err(CipherError::PlaintextTooLarge);
        }

        let (ciphertext, kms_key_id) = self.kms.encrypt(key, context, plaintext).await?;
        Ok(SealedDirect {
            ciphertext,
            kms_key_id,
            version: context.version(),
        })
    }

    /// Decrypts `sealed`, which KMS refuses unless `context` matches.
    pub async fn open(
        &self,
        context: &EncryptionContext,
        sealed: &SealedDirect,
    ) -> Result<Plaintext, CipherError> {
        // Checked before the KMS call: a version this build cannot read is our
        // bug to report, not a request worth spending KMS quota on.
        if sealed.version != context.version() {
            return Err(CipherError::UnsupportedVersion(sealed.version.get()));
        }

        let key = self.decrypt_key.resolve(&sealed.kms_key_id);
        Ok(self.kms.decrypt(&key, &sealed.ciphertext, context).await?)
    }
}
