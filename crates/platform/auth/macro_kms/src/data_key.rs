//! A 256-bit data key and local AES-256-GCM under it.

#[cfg(test)]
mod test;

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit};

use crate::error::CipherError;
use crate::secret::Plaintext;
use crate::types::{AeadCiphertext, Nonce};

/// AES-256's key length.
pub(crate) const DATA_KEY_LENGTH: usize = 32;

/// A data key in plaintext.
///
/// Lives only in memory, from the KMS call that produced or unwrapped it
/// until it is dropped. `aes-gcm` is built with `zeroize`, so the key schedule
/// is wiped on drop. Redacts its `Debug`; has no serialization.
pub struct DataKey {
    aead: Aes256Gcm,
}

/// A value sealed under a [`DataKey`], ready for its `nonce` and ciphertext
/// columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealedValue {
    /// The random nonce it was sealed with.
    pub nonce: Nonce,
    /// The ciphertext and tag.
    pub ciphertext: AeadCiphertext,
}

impl DataKey {
    /// Accepts exactly 32 bytes of key material from KMS.
    pub(crate) fn from_bytes(bytes: &[u8]) -> Result<Self, CipherError> {
        if bytes.len() != DATA_KEY_LENGTH {
            return Err(CipherError::InvalidDataKey);
        }
        let aead = Aes256Gcm::new_from_slice(bytes).map_err(|_| CipherError::InvalidDataKey)?;
        Ok(Self { aead })
    }

    /// Seals `plaintext` under a fresh random nonce, bound to
    /// `associated_data`: opening fails under any other associated data.
    pub fn seal(
        &self,
        associated_data: &[u8],
        plaintext: &[u8],
    ) -> Result<SealedValue, CipherError> {
        self.seal_with_nonce(Nonce::random(), associated_data, plaintext)
    }

    pub(crate) fn seal_with_nonce(
        &self,
        nonce: Nonce,
        associated_data: &[u8],
        plaintext: &[u8],
    ) -> Result<SealedValue, CipherError> {
        let ciphertext = self
            .aead
            .encrypt(
                nonce.as_bytes().into(),
                Payload {
                    msg: plaintext,
                    aad: associated_data,
                },
            )
            .map_err(|_| CipherError::Seal)?;
        Ok(SealedValue {
            nonce,
            ciphertext: AeadCiphertext::new(ciphertext),
        })
    }

    /// Opens a value sealed under this key with the same associated data.
    pub fn open(
        &self,
        associated_data: &[u8],
        nonce: &Nonce,
        ciphertext: &AeadCiphertext,
    ) -> Result<Plaintext, CipherError> {
        let plaintext = self
            .aead
            .decrypt(
                nonce.as_bytes().into(),
                Payload {
                    msg: ciphertext.as_bytes(),
                    aad: associated_data,
                },
            )
            .map_err(|_| CipherError::Open)?;
        Ok(Plaintext::new(plaintext))
    }
}

impl std::fmt::Debug for DataKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("DataKey(redacted)")
    }
}
