//! Keys: generating a local key pair, and the public keys a verifier trusts.

use p256::SecretKey;
use p256::elliptic_curve::zeroize::Zeroizing;
use p256::pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
use serde::{Deserialize, Serialize};

/// A public key a [`crate::Verifier`] trusts, by `kid`: one element of the
/// `CONNECTOR_TOKEN_PUBLIC_KEYS` JSON array.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicKey {
    /// The `kid` tokens signed by its private half carry.
    pub kid: String,
    /// The P-256 public key, SPKI PEM (`-----BEGIN PUBLIC KEY-----`).
    pub pem: String,
}

/// A freshly generated P-256 key pair.
pub struct KeyPair {
    /// The private key, PKCS#8 PEM. A secret: zeroed on drop.
    pub private_pem: Zeroizing<String>,
    /// SPKI PEM (`-----BEGIN PUBLIC KEY-----`).
    pub public_pem: String,
}

impl std::fmt::Debug for KeyPair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyPair")
            .field("public_pem", &self.public_pem)
            .finish_non_exhaustive()
    }
}

/// A key or verifier configuration that can't be used. Never quotes a key.
#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    /// The private key isn't a PKCS#8 PEM P-256 key.
    #[error("the private key is not a PKCS#8 PEM P-256 key")]
    Private,
    /// A public key isn't an SPKI PEM P-256 key.
    #[error("the public key with kid {kid:?} is not an SPKI PEM P-256 key")]
    Public {
        /// Which key.
        kid: String,
    },
    /// A `kid` is empty.
    #[error("a key ID (kid) is empty")]
    EmptyKid,
    /// Two keys share a `kid`.
    #[error("two public keys have the kid {0:?}")]
    DuplicateKid(String),
    /// A verifier was given no public key.
    #[error("no public key: a verifier needs at least one")]
    NoKeys,
    /// A required value is empty (`issuer`, `audience`).
    #[error("the {0} is empty")]
    Empty(&'static str),
    /// The system's random source or the encoder failed.
    #[error("generating the key failed")]
    Generate,
}

/// The most draws of 32 random bytes before giving up on a valid scalar
/// (each draw is invalid with probability about 2^-32).
const KEYGEN_ATTEMPTS: usize = 4;

/// A new P-256 key pair from the system's random source.
pub fn generate_keypair() -> Result<KeyPair, KeyError> {
    for _ in 0..KEYGEN_ATTEMPTS {
        let mut bytes = Zeroizing::new([0u8; 32]);
        getrandom::fill(bytes.as_mut()).map_err(|_| KeyError::Generate)?;
        let Ok(secret) = SecretKey::from_slice(bytes.as_ref()) else {
            continue;
        };
        let private_pem = secret
            .to_pkcs8_pem(LineEnding::LF)
            .map_err(|_| KeyError::Generate)?;
        let public_pem = secret
            .public_key()
            .to_public_key_pem(LineEnding::LF)
            .map_err(|_| KeyError::Generate)?;
        return Ok(KeyPair {
            private_pem,
            public_pem,
        });
    }
    Err(KeyError::Generate)
}
