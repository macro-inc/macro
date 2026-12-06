//! Encrypting stored values under an account's data key.
//!
//! AES-256-GCM with a random 96-bit nonce per write, so the same data key can
//! seal any number of values: at 2^32 writes per account the collision
//! probability of random nonces is still below 2^-32. Each value is bound by
//! its associated data to the account, the store and the key it was written
//! under, so a ciphertext copied to another row, store or account fails to
//! decrypt instead of being read as that row's value.

#[cfg(test)]
mod test;

use macro_kms::{AeadCiphertext, DataKey, Nonce};
use uuid::Uuid;

use crate::error::WhatsAppStoreError;

/// Which store a value belongs to: the `store` column of
/// `whatsapp_store_value`, and part of every value's associated data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum StoreName {
    Device,
    Identity,
    Session,
    SenderKey,
    AppStateSyncKey,
    AppStateVersion,
    Contact,
    ChatSettings,
    MessageSecret,
    NctSalt,
    LidByPn,
    PnByLid,
    PreKey,
    AppStateMutationMac,
    PrivacyToken,
    BufferedEvent,
    OutgoingEvent,
    /// Not a store: blobs sealed for callers by [`crate::PgWhatsAppStore::seal`],
    /// whose "key" is their purpose.
    Sealed,
}

impl StoreName {
    pub(crate) fn as_str(self) -> &'static str {
        self.into()
    }
}

/// A sealed value, ready for its `nonce` and `value` columns.
pub(crate) struct Sealed {
    pub(crate) nonce: Vec<u8>,
    pub(crate) value: Vec<u8>,
}

/// Seals and opens the values of one account under its data key.
pub(crate) struct ValueCipher {
    account_id: Uuid,
    data_key: DataKey,
}

impl ValueCipher {
    pub(crate) fn new(account_id: Uuid, data_key: DataKey) -> Self {
        Self {
            account_id,
            data_key,
        }
    }

    /// Encrypts a value stored under `key` in `store`. A composite key passes
    /// one part per component.
    pub(crate) fn seal(
        &self,
        store: StoreName,
        key: &[&[u8]],
        plaintext: &[u8],
    ) -> Result<Sealed, WhatsAppStoreError> {
        let sealed = self
            .data_key
            .seal(&associated_data(self.account_id, store, key), plaintext)
            .map_err(|_| WhatsAppStoreError::Encrypt)?;
        Ok(Sealed {
            nonce: sealed.nonce.as_bytes().to_vec(),
            value: sealed.ciphertext.as_bytes().to_vec(),
        })
    }

    /// Decrypts a value read from under `key` in `store`. Fails if the
    /// ciphertext was written for any other account, store or key.
    pub(crate) fn open(
        &self,
        store: StoreName,
        key: &[&[u8]],
        nonce: &[u8],
        value: &[u8],
    ) -> Result<Vec<u8>, WhatsAppStoreError> {
        let nonce = Nonce::from_stored(nonce).map_err(|_| WhatsAppStoreError::Decrypt)?;
        let plaintext = self
            .data_key
            .open(
                &associated_data(self.account_id, store, key),
                &nonce,
                &AeadCiphertext::from_stored(value.to_vec()),
            )
            .map_err(|_| WhatsAppStoreError::Decrypt)?;
        Ok(plaintext.expose().to_vec())
    }
}

/// `account_id | store | key…`: the account's 16 bytes, then each other part
/// prefixed by its length as a big-endian u32, so no two different
/// (store, key) pairs encode to the same bytes.
pub(crate) fn associated_data(account_id: Uuid, store: StoreName, key: &[&[u8]]) -> Vec<u8> {
    let store = store.as_str().as_bytes();
    let mut associated_data = Vec::with_capacity(
        16 + 4 + store.len() + key.iter().map(|part| 4 + part.len()).sum::<usize>(),
    );
    associated_data.extend_from_slice(account_id.as_bytes());
    for part in std::iter::once(store).chain(key.iter().copied()) {
        // Parts are keys and names, far below 4 GiB.
        let length = u32::try_from(part.len()).unwrap_or(u32::MAX);
        associated_data.extend_from_slice(&length.to_be_bytes());
        associated_data.extend_from_slice(part);
    }
    associated_data
}
