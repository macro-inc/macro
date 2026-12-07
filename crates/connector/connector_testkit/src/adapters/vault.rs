//! `Vault` with real AES-256-GCM, bound to (user, connection).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use async_trait::async_trait;
use connector_core::model::{ConnectionId, Credential, Error, MacroUserId, Result, Sealed};
use connector_core::ports::outbound::Vault;
use rand::rngs::StdRng;
use rand::{RngCore, SeedableRng};
use sha2::{Digest, Sha256};

mod encoding;

/// The first byte of every sealed value: the seal's layout version.
pub const SEAL_VERSION: u8 = 1;

/// AES-GCM's nonce length.
const NONCE_LEN: usize = 12;
/// AES-GCM's tag length.
const TAG_LEN: usize = 16;

/// Domain separation for the key, so a seed reused elsewhere (canaries, ids)
/// gives an unrelated key.
const KEY_DOMAIN: &[u8] = b"connector_testkit/FakeVault/key/v1\0";
/// Domain separation for the nonce generator.
const NONCE_DOMAIN: &[u8] = b"connector_testkit/FakeVault/nonce/v1\0";

/// `Vault` for tests: real AES-256-GCM under a key derived from the seed, with
/// (user, connection) as associated data, so a sealed value copied to another
/// row does not open. Stands in for the KMS envelope.
///
/// - Key: SHA-256 of a domain-separated seed. Two vaults with the same seed
///   open each other's values.
/// - Sealed bytes: [`SEAL_VERSION`], a 12-byte nonce drawn from a generator
///   seeded from the seed (so runs replay, and no two seals share a nonce),
///   then the ciphertext and tag.
/// - Associated data: the user ID's UTF-8, a `0x00` byte, then the connection
///   ID's UTF-8. User IDs are email-based and never contain `0x00`, so no two
///   (user, connection) pairs share associated data.
/// - Plaintext: a private, versioned encoding of the `Credential`.
///
/// A value that doesn't open (sealed for another user or connection, under
/// another key, tampered with, truncated, or of an unknown version) is
/// `Error::NeedsReauth(id)` for the connection asked about: the stored
/// credential is unusable and only a reconnect replaces it. While
/// [`FakeVault::set_unavailable`] is on, every seal and open is
/// `Error::Unavailable`, as when KMS is throttled or down.
pub struct FakeVault {
    cipher: Aes256Gcm,
    nonces: Mutex<StdRng>,
    unavailable: AtomicBool,
}

impl FakeVault {
    /// A vault whose key comes from `seed`.
    pub fn new(seed: u64) -> Self {
        let key = derive(KEY_DOMAIN, seed);
        FakeVault {
            cipher: Aes256Gcm::new(&key.into()),
            nonces: Mutex::new(StdRng::from_seed(derive(NONCE_DOMAIN, seed))),
            unavailable: AtomicBool::new(false),
        }
    }

    /// Makes every seal and open `Error::Unavailable` (a retryable KMS
    /// failure) until called with `false`.
    pub fn set_unavailable(&self, on: bool) {
        self.unavailable.store(on, Ordering::SeqCst);
    }

    fn nonce(&self) -> [u8; NONCE_LEN] {
        let mut nonce = [0u8; NONCE_LEN];
        self.nonces
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .fill_bytes(&mut nonce);
        nonce
    }
}

/// SHA-256 of `domain` then `seed`, big-endian.
fn derive(domain: &[u8], seed: u64) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(domain);
    hash.update(seed.to_be_bytes());
    hash.finalize().into()
}

/// The associated data binding a seal to (user, connection).
fn associated_data(user: &MacroUserId, id: &ConnectionId) -> Vec<u8> {
    let user = user.to_string();
    let mut aad = Vec::with_capacity(user.len() + 1 + id.0.len());
    aad.extend_from_slice(user.as_bytes());
    aad.push(0);
    aad.extend_from_slice(id.0.as_bytes());
    aad
}

#[async_trait]
impl Vault for FakeVault {
    async fn seal(&self, user: &MacroUserId, id: &ConnectionId, c: &Credential) -> Result<Sealed> {
        if self.unavailable.load(Ordering::SeqCst) {
            return Err(Error::Unavailable);
        }
        let nonce = self.nonce();
        let plaintext = encoding::encode(c);
        let ciphertext = self
            .cipher
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: &plaintext,
                    aad: &associated_data(user, id),
                },
            )
            .map_err(|_| Error::Unavailable)?;
        let mut sealed = Vec::with_capacity(1 + NONCE_LEN + ciphertext.len());
        sealed.push(SEAL_VERSION);
        sealed.extend_from_slice(&nonce);
        sealed.extend_from_slice(&ciphertext);
        Ok(Sealed(sealed))
    }

    async fn open(&self, user: &MacroUserId, id: &ConnectionId, s: &Sealed) -> Result<Credential> {
        if self.unavailable.load(Ordering::SeqCst) {
            return Err(Error::Unavailable);
        }
        let unusable = || Error::NeedsReauth(id.clone());
        let (version, rest) = s.0.split_first().ok_or_else(unusable)?;
        if *version != SEAL_VERSION || rest.len() < NONCE_LEN + TAG_LEN {
            return Err(unusable());
        }
        let (nonce, ciphertext) = rest.split_at(NONCE_LEN);
        let nonce: [u8; NONCE_LEN] = nonce.try_into().map_err(|_| unusable())?;
        let plaintext = self
            .cipher
            .decrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: ciphertext,
                    aad: &associated_data(user, id),
                },
            )
            .map_err(|_| unusable())?;
        encoding::decode(&plaintext).ok_or_else(unusable)
    }
}

#[cfg(test)]
mod test;
