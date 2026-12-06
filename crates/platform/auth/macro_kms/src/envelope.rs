//! Envelope encryption: a fresh KMS data key per write, AES-256-GCM locally.

#[cfg(test)]
mod test;

use crate::context::EncryptionContext;
use crate::data_key::DataKey;
use crate::error::CipherError;
use crate::kms::{DecryptKey, Kms};
use crate::secret::Plaintext;
use crate::types::{AeadCiphertext, KmsCiphertext, KmsKeyArn, KmsKeyId, Nonce, SchemeVersion};

/// The largest plaintext an envelope seals or opens.
pub const ENVELOPE_MAX_PLAINTEXT_BYTES: usize = 512 * 1024;

/// AES-GCM's tag length; every ciphertext is at least this long.
const TAG_LENGTH: usize = 16;

/// A KMS-wrapped 256-bit key is a few hundred bytes; anything this large is
/// not one.
const MAX_ENCRYPTED_DATA_KEY_BYTES: usize = 16 * 1024;

/// An envelope, ready for its columns.
///
/// Its serde form is the Codex `encrypted_state` JSONB object, byte vectors
/// as arrays of numbers.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SealedEnvelope {
    /// The scheme that produced it.
    pub version: SchemeVersion,
    /// The AES-GCM ciphertext and tag.
    pub ciphertext: AeadCiphertext,
    /// The data key, wrapped by KMS.
    pub encrypted_data_key: KmsCiphertext,
    /// The AES-GCM nonce.
    pub nonce: Nonce,
    /// The KMS key that wrapped the data key.
    pub kms_key_id: KmsKeyArn,
}

/// Seals secrets of any size up to 512 KiB under a fresh data key each.
///
/// Data keys are never cached: each seal and each open is one KMS call, so
/// KMS still gates every read.
#[derive(Clone)]
pub struct EnvelopeCipher<K> {
    kms: K,
    writer_key: Option<KmsKeyId>,
    decrypt_key: DecryptKey,
}

impl<K> EnvelopeCipher<K> {
    /// Generates data keys under `key`; unwraps with the key each row
    /// recorded.
    pub fn writer(kms: K, key: KmsKeyId) -> Self {
        Self {
            kms,
            writer_key: Some(key),
            decrypt_key: DecryptKey::Recorded,
        }
    }

    /// Opens only, unwrapping with the key each row recorded.
    pub fn reader(kms: K) -> Self {
        Self {
            kms,
            writer_key: None,
            decrypt_key: DecryptKey::Recorded,
        }
    }

    /// Generates data keys under `key` and unwraps only with `key`, ignoring
    /// the key a row recorded.
    pub fn pinned(kms: K, key: KmsKeyId) -> Self {
        Self {
            kms,
            writer_key: Some(key.clone()),
            decrypt_key: DecryptKey::Configured(key),
        }
    }
}

impl<K: Kms> EnvelopeCipher<K> {
    /// Seals `plaintext` under a fresh data key bound to `context`.
    pub async fn seal(
        &self,
        context: &EncryptionContext,
        plaintext: &Plaintext,
    ) -> Result<SealedEnvelope, CipherError> {
        let key = self.writer_key.as_ref().ok_or(CipherError::ReadOnly)?;
        if plaintext.expose().len() > ENVELOPE_MAX_PLAINTEXT_BYTES {
            return Err(CipherError::PlaintextTooLarge);
        }

        let data_key = self.kms.generate_data_key(key, context).await?;
        let sealed = data_key
            .plaintext
            .seal(&context.associated_data(), plaintext.expose())?;
        Ok(SealedEnvelope {
            version: context.version(),
            ciphertext: sealed.ciphertext,
            encrypted_data_key: data_key.ciphertext,
            nonce: sealed.nonce,
            kms_key_id: data_key.kms_key_id,
        })
    }

    /// Opens `envelope`, which fails unless `context` matches the one it was
    /// sealed with, both at KMS and in the associated data.
    pub async fn open(
        &self,
        context: &EncryptionContext,
        envelope: &SealedEnvelope,
    ) -> Result<Plaintext, CipherError> {
        if envelope.version != context.version() {
            return Err(CipherError::UnsupportedVersion(envelope.version.get()));
        }

        // The strictest of the checks the hand-written ciphers made, so a
        // malformed row is refused before it costs a KMS call. The nonce
        // length and a non-blank key id are guaranteed by their types.
        let ciphertext_length = envelope.ciphertext.as_bytes().len();
        let data_key_length = envelope.encrypted_data_key.as_bytes().len();
        let ciphertext_fits =
            (TAG_LENGTH..=ENVELOPE_MAX_PLAINTEXT_BYTES + TAG_LENGTH).contains(&ciphertext_length);
        let data_key_fits = (1..=MAX_ENCRYPTED_DATA_KEY_BYTES).contains(&data_key_length);
        if !ciphertext_fits || !data_key_fits {
            return Err(CipherError::MalformedEnvelope);
        }

        let key = self.decrypt_key.resolve(&envelope.kms_key_id);
        let data_key = self
            .kms
            .decrypt(&key, &envelope.encrypted_data_key, context)
            .await?;
        let data_key = DataKey::from_bytes(data_key.expose())?;
        data_key.open(
            &context.associated_data(),
            &envelope.nonce,
            &envelope.ciphertext,
        )
    }
}
