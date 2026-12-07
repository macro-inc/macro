//! Sealing small values at rest that aren't a user's credential (a session's
//! `FlowState`, a DCR client's secret). The Postgres repositories take a
//! `Sealer`; the binary builds one from a key in the service's secret.
//!
//! Production: [`AesSealer`], AES-256-GCM under keys from the service secret
//! ([`SealerKeys`], the `service.sealer` section of the secret documented in
//! [`crate::secrets`]).

#[cfg(test)]
mod test;

use std::collections::BTreeMap;
use std::fmt;

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit};
use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use connector_core::model::{Error, Result, Secret};
use serde::Deserialize;

/// Authenticated encryption bound to `aad`: a value sealed under one `aad`
/// doesn't open under another, so a sealed column copied to another row fails.
#[async_trait]
pub trait Sealer: Send + Sync {
    async fn seal(&self, aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>>;
    /// A tampered value, a wrong `aad` or an unknown key is `Unavailable`
    /// (never a panic).
    async fn open(&self, aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>>;
}

/// The first byte of every sealed value: the layout below.
const FORMAT: u8 = 1;
/// The format byte and the big-endian `u32` key ID.
const HEADER_LENGTH: usize = 5;
/// AES-GCM's 96-bit nonce.
const NONCE_LENGTH: usize = 12;
/// AES-256's key length.
const KEY_LENGTH: usize = 32;

/// The sealer's keys, as the service secret holds them:
///
/// ```json
/// { "current": 2, "keys": { "1": "<base64, 32 bytes>", "2": "<base64, 32 bytes>" } }
/// ```
///
/// `current` seals; every key in `keys` opens. To rotate: add the new key to
/// `keys` and deploy, so every instance can open values sealed under it; then
/// make it `current`; drop a retired key only once nothing sealed under it is
/// still stored (sessions expire in minutes; DCR client secrets live until
/// re-sealed). Make a key with `openssl rand -base64 32`.
#[derive(Clone, Debug, Deserialize)]
#[serde(from = "SealerKeysJson")]
pub struct SealerKeys {
    /// The ID of the key that seals.
    pub current: u32,
    /// Every key that opens, by ID, each base64 of 32 bytes.
    pub keys: BTreeMap<u32, Secret>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SealerKeysJson {
    current: u32,
    keys: BTreeMap<u32, String>,
}

impl From<SealerKeysJson> for SealerKeys {
    fn from(json: SealerKeysJson) -> Self {
        SealerKeys {
            current: json.current,
            keys: json
                .keys
                .into_iter()
                .map(|(id, key)| (id, Secret(key)))
                .collect(),
        }
    }
}

/// [`SealerKeys`] that can't make a sealer. Names key IDs, never key bytes.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SealerKeyError {
    /// `current` names no key in `keys`.
    #[error("sealer key {0} is current but missing")]
    NoCurrentKey(u32),
    /// The key isn't base64 of exactly 32 bytes.
    #[error("sealer key {0} is not base64 of 32 bytes")]
    Malformed(u32),
}

/// [`Sealer`] in AES-256-GCM with a random nonce per value.
///
/// A sealed value is `0x01 ‖ key ID (u32, big-endian) ‖ nonce (12) ‖
/// ciphertext ‖ tag (16)`. The associated data is the 5-byte header followed
/// by the caller's `aad`, so neither the key ID nor the binding can be
/// swapped. The current key seals; any key in the set opens.
pub struct AesSealer {
    current: u32,
    keys: BTreeMap<u32, Aes256Gcm>,
}

impl AesSealer {
    /// Fails unless every key is base64 of 32 bytes and `current` is one of them.
    pub fn new(keys: &SealerKeys) -> std::result::Result<Self, SealerKeyError> {
        if !keys.keys.contains_key(&keys.current) {
            return Err(SealerKeyError::NoCurrentKey(keys.current));
        }

        let mut ciphers = BTreeMap::new();
        for (&id, key) in &keys.keys {
            let bytes = STANDARD
                .decode(key.0.trim())
                .map_err(|_| SealerKeyError::Malformed(id))?;
            if bytes.len() != KEY_LENGTH {
                return Err(SealerKeyError::Malformed(id));
            }
            let cipher =
                Aes256Gcm::new_from_slice(&bytes).map_err(|_| SealerKeyError::Malformed(id))?;
            ciphers.insert(id, cipher);
        }

        Ok(AesSealer {
            current: keys.current,
            keys: ciphers,
        })
    }

    fn seal_with_nonce(
        &self,
        nonce: [u8; NONCE_LENGTH],
        aad: &[u8],
        plaintext: &[u8],
    ) -> Result<Vec<u8>> {
        let cipher = self.keys.get(&self.current).ok_or(Error::Unavailable)?;
        let header = header(self.current);
        let ciphertext = cipher
            .encrypt(
                &nonce.into(),
                Payload {
                    msg: plaintext,
                    aad: &[header.as_slice(), aad].concat(),
                },
            )
            .map_err(|_| Error::Unavailable)?;
        Ok([header.as_slice(), &nonce, &ciphertext].concat())
    }
}

fn header(key: u32) -> [u8; HEADER_LENGTH] {
    let [a, b, c, d] = key.to_be_bytes();
    [FORMAT, a, b, c, d]
}

#[async_trait]
impl Sealer for AesSealer {
    async fn seal(&self, aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
        let mut nonce = [0u8; NONCE_LENGTH];
        getrandom::fill(&mut nonce).map_err(|_| Error::Unavailable)?;
        self.seal_with_nonce(nonce, aad, plaintext)
    }

    async fn open(&self, aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
        let (header, rest) = sealed
            .split_first_chunk::<HEADER_LENGTH>()
            .ok_or(Error::Unavailable)?;
        let [format, a, b, c, d] = *header;
        if format != FORMAT {
            return Err(Error::Unavailable);
        }
        let cipher = self
            .keys
            .get(&u32::from_be_bytes([a, b, c, d]))
            .ok_or(Error::Unavailable)?;

        let (nonce, ciphertext) = rest
            .split_first_chunk::<NONCE_LENGTH>()
            .ok_or(Error::Unavailable)?;
        cipher
            .decrypt(
                &(*nonce).into(),
                Payload {
                    msg: ciphertext,
                    aad: &[header.as_slice(), aad].concat(),
                },
            )
            .map_err(|_| Error::Unavailable)
    }
}

impl fmt::Debug for AesSealer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AesSealer")
            .field("current", &self.current)
            .field("keys", &self.keys.keys().collect::<Vec<_>>())
            .finish()
    }
}
